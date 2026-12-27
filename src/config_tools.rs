//! Zero-GPU configuration, catalog, and render-plan helpers shared by the CLI.

use std::{
    collections::BTreeSet,
    fmt::Write,
    io::Write as _,
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::Serialize;

use crate::{
    cli::InitConfigArgs,
    config::{
        CONFIG_VERSION, CameraKind, ConfigSchema, LightingConfig, LightingPreset, MAX_ATLAS_GAP,
        MaterialMode, NormalizedConfig, OutputConfig, PresetCatalog, RenderConfig, SceneConfig,
        UpAxis, ViewConfig, config_schema, expand_view_tokens, parse_background_color,
        preset_catalog,
    },
    renderer::{RenderedTile, compute_atlas_layout},
};

#[derive(Debug, Serialize)]
pub(crate) struct StarterJobFile {
    version: u32,
    scene: SceneConfig,
    render: RenderConfig,
    lighting: LightingConfig,
    views: Vec<ViewConfig>,
    output: OutputConfig,
}

pub(crate) fn build_init_config(args: &InitConfigArgs) -> anyhow::Result<(String, RenderPlan)> {
    if args.atlas == Some(0) {
        anyhow::bail!("atlas column count must be positive");
    }
    if args.atlas_gap > MAX_ATLAS_GAP {
        anyhow::bail!("atlas gap must be between 0 and {MAX_ATLAS_GAP} pixels");
    }
    let tokens: Vec<String> = if args.views.is_empty() {
        vec!["hero4".to_owned()]
    } else {
        args.views.clone()
    };
    let views: Vec<ViewConfig> = expand_view_tokens(&tokens)
        .map_err(anyhow::Error::msg)?
        .into_iter()
        .map(|view| ViewConfig::named(view, CameraKind::Perspective))
        .collect();
    let background = args
        .background
        .clone()
        .unwrap_or_else(|| args.preset.default_background().to_owned());
    parse_background_color(&background)?;
    let starter = StarterJobFile {
        version: CONFIG_VERSION,
        scene: SceneConfig {
            source: args.scene.clone(),
            up_axis: UpAxis::Y,
            units: None,
        },
        render: RenderConfig {
            background,
            material_mode: args.preset.default_material_mode(),
            atlas_columns: args.atlas,
            atlas_gap: args.atlas_gap,
            ..RenderConfig::default()
        },
        lighting: LightingConfig {
            preset: args.preset,
            ambient: args.preset.default_ambient(),
            intensity: args.preset.default_intensity(),
            ..LightingConfig::default()
        },
        views,
        output: OutputConfig::default(),
    };
    let yaml = serde_yaml::to_string(&starter)?;
    let validated = NormalizedConfig::from_yaml_bytes(yaml.as_bytes(), Path::new("."))?;
    let plan = build_render_plan(&validated)?;
    Ok((yaml, plan))
}

pub(crate) fn write_file_atomic(path: &Path, contents: &[u8], force: bool) -> anyhow::Result<()> {
    if path.exists() && !force {
        anyhow::bail!(
            "refusing to overwrite existing file '{}' without --force",
            path.display()
        );
    }
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("failed to create directory '{}'", parent.display()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("look_config");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .with_context(|| format!("failed to create temp file '{}'", tmp_path.display()))?;
    if let Err(err) = file.write_all(contents).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err)
            .with_context(|| format!("failed to write temp file '{}'", tmp_path.display()));
    }
    drop(file);
    if !force && path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
        anyhow::bail!(
            "refusing to overwrite existing file '{}' without --force",
            path.display()
        );
    }
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err).with_context(|| {
            format!(
                "failed to move '{}' into '{}'",
                tmp_path.display(),
                path.display()
            )
        });
    }
    Ok(())
}

pub(crate) fn format_config_schema_human(schema: &ConfigSchema) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "config_version: {} (deny_unknown_fields={})",
        schema.config_version, schema.deny_unknown_fields
    );
    let _ = writeln!(
        out,
        "bounds: max_resolution={}, max_atlas_gap={}, padding={}..={}, max_turntable_count={}, elevation={}..={}",
        schema.bounds.max_resolution,
        schema.bounds.max_atlas_gap,
        schema.bounds.min_framing_padding,
        schema.bounds.max_framing_padding,
        schema.bounds.max_turntable_count,
        schema.bounds.min_elevation_degrees,
        schema.bounds.max_elevation_degrees,
    );
    let _ = writeln!(
        out,
        "lighting_presets: {}",
        schema.enums.lighting_presets.join(",")
    );
    let _ = writeln!(out, "view_groups: {}", schema.enums.view_groups.join(","));
    let _ = writeln!(out, "sheets: {}", schema.enums.sheets.join(","));
    let _ = writeln!(
        out,
        "background_palettes: {}",
        schema.enums.background_palettes.join(",")
    );
    out.push_str("sections:\n");
    for section in &schema.sections {
        let field_names: Vec<&str> = section.fields.iter().map(|f| f.name).collect();
        let _ = writeln!(
            out,
            "  {} (deny_unknown_fields={}): {}",
            section.name,
            section.deny_unknown_fields,
            field_names.join(", ")
        );
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ConfigDiffEntry {
    pub(crate) field: String,
    pub(crate) left: serde_json::Value,
    pub(crate) right: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ConfigDiffReport {
    pub(crate) status: &'static str,
    pub(crate) identical: bool,
    pub(crate) left: PathBuf,
    pub(crate) right: PathBuf,
    pub(crate) differences: Vec<ConfigDiffEntry>,
}

pub(crate) fn collect_json_diffs(
    prefix: &str,
    left: &serde_json::Value,
    right: &serde_json::Value,
    out: &mut Vec<ConfigDiffEntry>,
) {
    if left == right {
        return;
    }
    if let (serde_json::Value::Object(lmap), serde_json::Value::Object(rmap)) = (left, right) {
        let mut keys = BTreeSet::new();
        for key in lmap.keys().chain(rmap.keys()) {
            keys.insert(key.as_str());
        }
        for key in keys {
            let field = if prefix.is_empty() {
                key.to_owned()
            } else {
                format!("{prefix}.{key}")
            };
            let lv = lmap.get(key).unwrap_or(&serde_json::Value::Null);
            let rv = rmap.get(key).unwrap_or(&serde_json::Value::Null);
            collect_json_diffs(&field, lv, rv, out);
        }
        return;
    }
    out.push(ConfigDiffEntry {
        field: prefix.to_owned(),
        left: left.clone(),
        right: right.clone(),
    });
}

pub(crate) fn diff_render_plans(
    left_path: &Path,
    left: &RenderPlan,
    right_path: &Path,
    right: &RenderPlan,
) -> anyhow::Result<ConfigDiffReport> {
    let lv = serde_json::to_value(left)?;
    let rv = serde_json::to_value(right)?;
    let mut differences = Vec::new();
    collect_json_diffs("", &lv, &rv, &mut differences);
    Ok(ConfigDiffReport {
        status: "ok",
        identical: differences.is_empty(),
        left: left_path.to_path_buf(),
        right: right_path.to_path_buf(),
        differences,
    })
}

pub(crate) fn format_config_diff_human(report: &ConfigDiffReport) -> String {
    if report.identical {
        return "identical\n".to_owned();
    }
    let mut out = String::new();
    for entry in &report.differences {
        let _ = writeln!(
            out,
            "diff {}: {} -> {}",
            entry.field, entry.left, entry.right
        );
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ExplainFieldEntry {
    pub(crate) value: serde_json::Value,
    pub(crate) source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ExplainConfigReport {
    pub(crate) status: &'static str,
    pub(crate) config: PathBuf,
    pub(crate) fields: std::collections::BTreeMap<String, ExplainFieldEntry>,
}

pub(crate) fn insert_explained_section(
    out: &mut std::collections::BTreeMap<String, ExplainFieldEntry>,
    section: &str,
    effective: serde_json::Value,
    defaults: &serde_json::Value,
) {
    if let (serde_json::Value::Object(eff_map), serde_json::Value::Object(def_map)) =
        (effective, defaults)
    {
        for (key, value) in eff_map {
            let source = match def_map.get(&key) {
                Some(default_val) if default_val == &value => "default",
                _ => "yaml",
            };
            out.insert(
                format!("{section}.{key}"),
                ExplainFieldEntry { value, source },
            );
        }
    }
}

pub(crate) fn explain_normalized_config(
    config_path: &Path,
    config: &NormalizedConfig,
) -> anyhow::Result<ExplainConfigReport> {
    let mut fields = std::collections::BTreeMap::new();
    let default_scene = serde_json::json!({
        "up_axis": UpAxis::Y,
        "units": serde_json::Value::Null,
    });
    insert_explained_section(
        &mut fields,
        "scene",
        serde_json::to_value(&config.scene)?,
        &default_scene,
    );
    insert_explained_section(
        &mut fields,
        "render",
        serde_json::to_value(&config.render)?,
        &serde_json::to_value(RenderConfig::default())?,
    );
    insert_explained_section(
        &mut fields,
        "lighting",
        serde_json::to_value(&config.lighting)?,
        &serde_json::to_value(LightingConfig::default())?,
    );
    insert_explained_section(
        &mut fields,
        "output",
        serde_json::to_value(&config.output)?,
        &serde_json::to_value(OutputConfig::default())?,
    );
    fields.insert(
        "views".to_owned(),
        ExplainFieldEntry {
            value: serde_json::to_value(&config.views)?,
            source: "yaml",
        },
    );
    Ok(ExplainConfigReport {
        status: "ok",
        config: config_path.to_path_buf(),
        fields,
    })
}

pub(crate) fn format_explain_config_human(report: &ExplainConfigReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "config: {}", report.config.display());
    for (field, entry) in &report.fields {
        let _ = writeln!(out, "  {field}: {} [{}]", entry.value, entry.source);
    }
    out
}

pub(crate) fn merge_yaml_mappings(base: &mut serde_yaml::Value, overlay: serde_yaml::Value) {
    if let (serde_yaml::Value::Mapping(base_map), serde_yaml::Value::Mapping(overlay_map)) =
        (base, overlay)
    {
        for (key, value) in overlay_map {
            match base_map.get_mut(&key) {
                Some(existing) if existing.is_mapping() && value.is_mapping() => {
                    merge_yaml_mappings(existing, value);
                }
                _ => {
                    base_map.insert(key, value);
                }
            }
        }
    }
}

pub(crate) fn merge_config_bytes(
    base_bytes: &[u8],
    override_bytes: &[u8],
    base_dir: &Path,
) -> anyhow::Result<(String, RenderPlan)> {
    let mut base_val: serde_yaml::Value =
        serde_yaml::from_slice(base_bytes).context("invalid base YAML configuration")?;
    let override_val: serde_yaml::Value =
        serde_yaml::from_slice(override_bytes).context("invalid override YAML configuration")?;
    if !base_val.is_mapping() {
        anyhow::bail!("base configuration must be a YAML mapping");
    }
    if !override_val.is_mapping() {
        anyhow::bail!("override configuration must be a YAML mapping");
    }
    merge_yaml_mappings(&mut base_val, override_val);
    let yaml = serde_yaml::to_string(&base_val)?;
    let validated = NormalizedConfig::from_yaml_bytes(yaml.as_bytes(), base_dir)?;
    let plan = build_render_plan(&validated)?;
    Ok((yaml, plan))
}

pub(crate) fn normalize_config_bytes(
    bytes: &[u8],
    base_dir: &Path,
) -> anyhow::Result<(String, RenderPlan)> {
    let config = NormalizedConfig::from_yaml_bytes(bytes, base_dir)?;
    let plan = build_render_plan(&config)?;
    let canonical = StarterJobFile {
        version: CONFIG_VERSION,
        scene: config.scene,
        render: config.render,
        lighting: config.lighting,
        views: config.views,
        output: config.output,
    };
    let yaml = serde_yaml::to_string(&canonical)?;
    Ok((yaml, plan))
}

pub(crate) const SUPPORTED_SCENE_FORMATS: [&str; 4] = ["glb", "stl", "step", "stp"];

pub(crate) const ZERO_GPU_SUBCOMMANDS: [&str; 14] = [
    "capabilities",
    "config-schema",
    "diff-config",
    "explain-config",
    "init-config",
    "inspect",
    "list-backgrounds",
    "list-lighting",
    "list-materials",
    "list-views",
    "merge-config",
    "normalize-config",
    "presets",
    "validate",
];

pub(crate) fn capabilities_json() -> serde_json::Value {
    let catalog = preset_catalog();
    let schema = config_schema();
    serde_json::json!({
        "status": "ok",
        "formats": SUPPORTED_SCENE_FORMATS,
        "material_modes": schema.enums.material_modes,
        "lighting_presets": catalog.lighting_presets.iter().map(|p| p.cli_name).collect::<Vec<_>>(),
        "background_palettes": catalog.background_palettes.iter().map(|p| p.id).collect::<Vec<_>>(),
        "named_backgrounds": catalog.named_backgrounds,
        "views": catalog.views.iter().map(|v| v.id).collect::<Vec<_>>(),
        "view_groups": catalog.view_groups.iter().map(|g| g.id).collect::<Vec<_>>(),
        "sheets": catalog.sheets.iter().map(|s| s.cli_name).collect::<Vec<_>>(),
        "zero_gpu_subcommands": ZERO_GPU_SUBCOMMANDS,
    })
}

pub(crate) fn format_capabilities_human(caps: &serde_json::Value) -> String {
    let join = |key: &str| -> String {
        caps[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default()
    };
    let mut out = String::new();
    let _ = writeln!(out, "formats: {}", join("formats"));
    let _ = writeln!(out, "material_modes: {}", join("material_modes"));
    let _ = writeln!(out, "lighting_presets: {}", join("lighting_presets"));
    let _ = writeln!(out, "background_palettes: {}", join("background_palettes"));
    let _ = writeln!(out, "named_backgrounds: {}", join("named_backgrounds"));
    let _ = writeln!(out, "views: {}", join("views"));
    let _ = writeln!(out, "view_groups: {}", join("view_groups"));
    let _ = writeln!(out, "sheets: {}", join("sheets"));
    let _ = writeln!(
        out,
        "zero_gpu_subcommands: {}",
        join("zero_gpu_subcommands")
    );
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PresetSection {
    Views,
    ViewGroups,
    Lighting,
    Materials,
    Backgrounds,
    Sheets,
}

impl PresetSection {
    #[cfg(test)]
    pub(crate) const ALL: &'static [Self] = &[
        Self::Views,
        Self::ViewGroups,
        Self::Lighting,
        Self::Materials,
        Self::Backgrounds,
        Self::Sheets,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Views => "views",
            Self::ViewGroups => "view-groups",
            Self::Lighting => "lighting",
            Self::Materials => "materials",
            Self::Backgrounds => "backgrounds",
            Self::Sheets => "sheets",
        }
    }

    pub(crate) fn parse(value: &str) -> anyhow::Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "views" => Ok(Self::Views),
            "view-groups" | "view_groups" => Ok(Self::ViewGroups),
            "lighting" => Ok(Self::Lighting),
            "materials" => Ok(Self::Materials),
            "backgrounds" => Ok(Self::Backgrounds),
            "sheets" => Ok(Self::Sheets),
            other => anyhow::bail!(
                "unknown presets section '{other}'; expected one of views, view-groups, lighting, materials, backgrounds, sheets"
            ),
        }
    }
}

pub(crate) fn presets_section_json(
    catalog: &PresetCatalog,
    section: PresetSection,
) -> serde_json::Value {
    match section {
        PresetSection::Views => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "views": catalog.views,
        }),
        PresetSection::ViewGroups => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "view_groups": catalog.view_groups,
        }),
        PresetSection::Lighting => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "lighting_presets": catalog.lighting_presets,
        }),
        PresetSection::Materials => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "materials": ["technical", "source"],
        }),
        PresetSection::Backgrounds => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "background_palettes": catalog.background_palettes,
            "named_backgrounds": catalog.named_backgrounds,
        }),
        PresetSection::Sheets => serde_json::json!({
            "status": "ok",
            "section": section.name(),
            "sheets": catalog.sheets,
        }),
    }
}

pub(crate) fn format_presets_section_human(
    catalog: &PresetCatalog,
    section: PresetSection,
) -> String {
    let mut out = String::new();
    match section {
        PresetSection::Lighting => {
            out.push_str("lighting presets:\n");
            for preset in &catalog.lighting_presets {
                let _ = writeln!(
                    out,
                    "  {} (bg={}, ambient={}, intensity={})",
                    preset.cli_name,
                    preset.default_background,
                    preset.default_ambient,
                    preset.default_intensity
                );
            }
        }
        PresetSection::Views => {
            out.push_str("views:\n");
            for view in &catalog.views {
                let _ = writeln!(out, "  {}", view.id);
            }
        }
        PresetSection::ViewGroups => {
            out.push_str("view groups:\n");
            for group in &catalog.view_groups {
                let _ = writeln!(out, "  {} (views={})", group.id, group.views.join(","));
            }
        }
        PresetSection::Materials => {
            out.push_str("materials:\n  technical\n  source\n");
        }
        PresetSection::Sheets => {
            out.push_str("sheets:\n");
            for sheet in &catalog.sheets {
                let _ = writeln!(
                    out,
                    "  {} (cols={}, views={})",
                    sheet.cli_name,
                    sheet.atlas_columns,
                    sheet.views.join(",")
                );
            }
        }
        PresetSection::Backgrounds => {
            out.push_str("background palettes:\n");
            for palette in &catalog.background_palettes {
                let _ = writeln!(out, "  {} ({})", palette.id, palette.hex);
            }
        }
    }
    out
}

pub(crate) fn list_views_json(catalog: &PresetCatalog) -> serde_json::Value {
    serde_json::json!({
        "status": "ok",
        "views": catalog.views,
        "view_groups": catalog.view_groups,
    })
}

pub(crate) fn format_list_views_human(catalog: &PresetCatalog) -> String {
    let mut out = String::new();
    out.push_str(&format_presets_section_human(catalog, PresetSection::Views));
    out.push_str(&format_presets_section_human(
        catalog,
        PresetSection::ViewGroups,
    ));
    out
}

pub(crate) fn list_backgrounds_json(catalog: &PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Backgrounds)
}

pub(crate) fn format_list_backgrounds_human(catalog: &PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Backgrounds)
}

pub(crate) fn list_lighting_json(catalog: &PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Lighting)
}

pub(crate) fn format_list_lighting_human(catalog: &PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Lighting)
}

pub(crate) fn list_materials_json(catalog: &PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Materials)
}

pub(crate) fn format_list_materials_human(catalog: &PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Materials)
}

pub(crate) fn format_presets_human(catalog: &PresetCatalog) -> String {
    let mut out = String::new();
    for section in [
        PresetSection::Lighting,
        PresetSection::Views,
        PresetSection::ViewGroups,
        PresetSection::Sheets,
        PresetSection::Backgrounds,
    ] {
        out.push_str(&format_presets_section_human(catalog, section));
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AtlasPlan {
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) gap: u32,
    pub(crate) tiles: Vec<RenderedTile>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct RenderPlan {
    pub(crate) status: &'static str,
    pub(crate) dry_run: bool,
    pub(crate) scene: PathBuf,
    pub(crate) resolution: [u32; 2],
    pub(crate) background: String,
    pub(crate) material_mode: MaterialMode,
    pub(crate) preset: LightingPreset,
    pub(crate) padding: f32,
    pub(crate) views: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) atlas: Option<AtlasPlan>,
}

pub(crate) fn build_render_plan(config: &NormalizedConfig) -> anyhow::Result<RenderPlan> {
    config.validate()?;
    let atlas = match config.render.atlas_columns {
        Some(requested_columns) => {
            let view_ids: Vec<&str> = config.views.iter().map(|v| v.id.as_str()).collect();
            let layout = compute_atlas_layout(
                &view_ids,
                config.render.resolution[0],
                config.render.resolution[1],
                requested_columns,
                config.render.atlas_gap,
            )?;
            Some(AtlasPlan {
                columns: layout.columns,
                rows: layout.rows,
                width: layout.width,
                height: layout.height,
                gap: config.render.atlas_gap,
                tiles: layout.tiles,
            })
        }
        None => None,
    };
    Ok(RenderPlan {
        status: "ok",
        dry_run: true,
        scene: config.scene.source.clone(),
        resolution: config.render.resolution,
        background: config.render.background.clone(),
        material_mode: config.render.material_mode,
        preset: config.lighting.preset,
        padding: config.render.padding,
        views: config.views.iter().map(|v| v.id.clone()).collect(),
        atlas,
    })
}

pub(crate) fn format_render_plan_human(plan: &RenderPlan) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "dry-run: {}", plan.scene.display());
    let _ = writeln!(
        out,
        "resolution: {}x{}",
        plan.resolution[0], plan.resolution[1]
    );
    let _ = writeln!(out, "views: {}", plan.views.join(","));
    if let Some(atlas) = &plan.atlas {
        let _ = writeln!(
            out,
            "atlas: {}x{} ({}x{} grid, gap={})",
            atlas.width, atlas.height, atlas.columns, atlas.rows, atlas.gap
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use clap::Parser;

    use super::*;
    use crate::{
        cli::{Cli, Command, should_imply_render},
        config::{
            BACKGROUND_PALETTES, MAX_FRAMING_PADDING, MAX_TURNTABLE_COUNT, NAMED_BACKGROUNDS,
            NamedView, VIEW_GROUP_NAMES, ViewSheet,
        },
    };
    #[test]
    fn preset_catalog_json_is_deterministic_and_complete() {
        let first = preset_catalog();
        let second = preset_catalog();
        let json_a = serde_json::to_string_pretty(&first).unwrap();
        let json_b = serde_json::to_string_pretty(&second).unwrap();
        assert_eq!(json_a, json_b);

        assert_eq!(first.lighting_presets.len(), LightingPreset::ALL.len());
        assert_eq!(first.views.len(), NamedView::ALL.len());
        assert_eq!(first.sheets.len(), ViewSheet::ALL.len());
        assert_eq!(first.background_palettes.len(), BACKGROUND_PALETTES.len());
        assert_eq!(first.named_backgrounds.len(), NAMED_BACKGROUNDS.len());

        let preset_ids: Vec<&str> = first.lighting_presets.iter().map(|p| p.id).collect();
        let expected_presets: Vec<&str> = LightingPreset::ALL.iter().map(|p| p.id()).collect();
        assert_eq!(preset_ids, expected_presets);

        let view_ids: Vec<&str> = first.views.iter().map(|v| v.id).collect();
        let expected_views: Vec<&str> = NamedView::ALL.iter().map(|v| v.id()).collect();
        assert_eq!(view_ids, expected_views);

        let group_ids: Vec<&str> = first.view_groups.iter().map(|g| g.id).collect();
        assert_eq!(group_ids, crate::config::VIEW_GROUP_NAMES);
        let human_a = format_presets_human(&first);
        let human_b = format_presets_human(&second);
        assert_eq!(human_a, human_b);
        assert!(human_a.contains("view groups:\n"));
        for group in &first.view_groups {
            let expanded: Vec<&str> = crate::config::expand_view_token(group.id)
                .unwrap()
                .into_iter()
                .map(NamedView::id)
                .collect();
            assert_eq!(group.views, expanded);
            let line = format!("  {} (views={})", group.id, group.views.join(","));
            assert!(human_a.contains(&line));
        }

        let sheet_ids: Vec<&str> = first.sheets.iter().map(|s| s.id).collect();
        let expected_sheets: Vec<&str> = ViewSheet::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(sheet_ids, expected_sheets);

        let palette_ids: Vec<&str> = first.background_palettes.iter().map(|p| p.id).collect();
        let expected_palettes: Vec<&str> = BACKGROUND_PALETTES.iter().map(|(id, _)| *id).collect();
        assert_eq!(palette_ids, expected_palettes);
    }
    #[test]
    fn dry_run_flag_parses_and_builds_deterministic_atlas_plan() {
        let cli = Cli::try_parse_from([
            "look",
            "render",
            "nonexistent.glb",
            "--views",
            "hero4",
            "--resolution",
            "100x80",
            "--atlas",
            "2",
            "--atlas-gap",
            "8",
            "--dry-run",
            "--json",
        ])
        .unwrap();
        let args = match cli.command {
            Command::Render(args) => *args,
            _ => panic!("expected render command"),
        };
        assert!(args.dry_run);
        assert!(args.json);
        let views = expand_view_tokens(&args.views)
            .unwrap()
            .into_iter()
            .map(|view| ViewConfig::named(view, args.camera))
            .collect();
        let config = NormalizedConfig {
            scene: SceneConfig {
                source: args.scene.unwrap(),
                up_axis: args.up_axis,
                units: None,
            },
            render: RenderConfig {
                resolution: args.resolution,
                atlas_columns: args.atlas,
                atlas_gap: args.atlas_gap,
                ..RenderConfig::default()
            },
            lighting: LightingConfig::default(),
            views,
            output: OutputConfig::default(),
        };
        let plan_a = build_render_plan(&config).unwrap();
        let plan_b = build_render_plan(&config).unwrap();
        let json_a = serde_json::to_string_pretty(&plan_a).unwrap();
        let json_b = serde_json::to_string_pretty(&plan_b).unwrap();
        assert_eq!(json_a, json_b);

        let parsed: serde_json::Value = serde_json::from_str(&json_a).unwrap();
        assert_eq!(parsed["dry_run"], true);
        assert_eq!(parsed["status"], "ok");
        assert_eq!(
            parsed["views"],
            serde_json::json!(["iso", "front", "right", "top"])
        );
        assert_eq!(parsed["atlas"]["columns"], 2);
        assert_eq!(parsed["atlas"]["rows"], 2);
        assert_eq!(parsed["atlas"]["gap"], 8);
        assert_eq!(parsed["atlas"]["width"], 208);
        assert_eq!(parsed["atlas"]["height"], 168);
        assert_eq!(parsed["atlas"]["tiles"][1]["x"], 108);
        assert_eq!(parsed["atlas"]["tiles"][2]["y"], 88);
        assert!(format_render_plan_human(&plan_a).contains("atlas: 208x168 (2x2 grid, gap=8)"));

        let mut bad = config;
        bad.render.atlas_gap = 65;
        assert!(build_render_plan(&bad).is_err());
    }

    #[test]
    fn validate_command_parses_and_validates_yaml_without_gpu() {
        let args = vec![
            OsString::from("look"),
            OsString::from("validate"),
            OsString::from("job.yaml"),
        ];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "validate", "job.yaml", "--json"]).unwrap();
        match parsed.command {
            Command::Validate(v) => {
                assert_eq!(v.config, PathBuf::from("job.yaml"));
                assert!(v.json);
            }
            _ => panic!("expected validate command"),
        }

        let valid_yaml = br#"
version: 1
scene:
  source: missing_model.glb
render:
  resolution: [128, 96]
  background: studio
  atlas_columns: 2
  atlas_gap: 8
  padding: 0.2
sheet: contact
"#;
        let cfg_a = NormalizedConfig::from_yaml_bytes(valid_yaml, Path::new(".")).unwrap();
        let cfg_b = NormalizedConfig::from_yaml_bytes(valid_yaml, Path::new(".")).unwrap();
        let plan_a = build_render_plan(&cfg_a).unwrap();
        let plan_b = build_render_plan(&cfg_b).unwrap();
        assert_eq!(
            serde_json::to_string_pretty(&plan_a).unwrap(),
            serde_json::to_string_pretty(&plan_b).unwrap()
        );
        assert_eq!(
            format_render_plan_human(&plan_a),
            format_render_plan_human(&plan_b)
        );
        assert_eq!(plan_a.atlas.as_ref().unwrap().width, 264);
        assert_eq!(plan_a.atlas.as_ref().unwrap().height, 200);

        let unknown_field = br#"
version: 1
scene:
  source: missing_model.glb
extra_field: true
views:
  - id: iso
    direction: [1.0, 1.0, 1.0]
"#;
        assert!(NormalizedConfig::from_yaml_bytes(unknown_field, Path::new(".")).is_err());

        let bad_gap = br#"
version: 1
scene:
  source: missing_model.glb
render:
  atlas_gap: 65
views:
  - id: iso
    direction: [1.0, 1.0, 1.0]
"#;
        assert!(NormalizedConfig::from_yaml_bytes(bad_gap, Path::new(".")).is_err());

        let bad_padding = br#"
version: 1
scene:
  source: missing_model.glb
render:
  padding: 0.6
views:
  - id: iso
    direction: [1.0, 1.0, 1.0]
"#;
        assert!(NormalizedConfig::from_yaml_bytes(bad_padding, Path::new(".")).is_err());
    }

    #[test]
    fn init_config_generates_deterministic_schema_valid_yaml() {
        let args = vec![OsString::from("look"), OsString::from("init-config")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from([
            "look",
            "init-config",
            "--preset",
            "blueprint",
            "--views",
            "turnaround",
            "--atlas",
            "2",
            "--atlas-gap",
            "12",
            "--background",
            "slate",
            "--json",
        ])
        .unwrap();
        let init_args = match parsed.command {
            Command::InitConfig(init) => init,
            _ => panic!("expected init-config command"),
        };
        assert_eq!(init_args.preset, LightingPreset::Blueprint);
        assert_eq!(init_args.atlas, Some(2));
        assert_eq!(init_args.atlas_gap, 12);
        assert_eq!(init_args.background.as_deref(), Some("slate"));
        assert!(init_args.json);

        let (yaml_a, plan_a) = build_init_config(&init_args).unwrap();
        let (yaml_b, plan_b) = build_init_config(&init_args).unwrap();
        assert_eq!(yaml_a, yaml_b);
        assert_eq!(
            serde_json::to_string_pretty(&plan_a).unwrap(),
            serde_json::to_string_pretty(&plan_b).unwrap()
        );
        let round_tripped =
            NormalizedConfig::from_yaml_bytes(yaml_a.as_bytes(), Path::new(".")).unwrap();
        assert_eq!(round_tripped.render.background, "slate");
        assert_eq!(round_tripped.render.atlas_columns, Some(2));
        assert_eq!(round_tripped.render.atlas_gap, 12);
        assert_eq!(round_tripped.lighting.preset, LightingPreset::Blueprint);
        assert_eq!(plan_a.views, vec!["front", "right", "rear", "left"]);

        let bad_gap = InitConfigArgs {
            atlas_gap: MAX_ATLAS_GAP + 1,
            scene: PathBuf::from("model.glb"),
            preset: LightingPreset::Studio,
            views: Vec::new(),
            atlas: None,
            background: None,
            output: None,
            force: false,
            json: false,
        };
        assert!(build_init_config(&bad_gap).is_err());

        let bad_bg = InitConfigArgs {
            background: Some("not_a_palette".to_owned()),
            scene: PathBuf::from("model.glb"),
            preset: LightingPreset::Studio,
            views: Vec::new(),
            atlas: None,
            atlas_gap: 0,
            output: None,
            force: false,
            json: false,
        };
        assert!(build_init_config(&bad_bg).is_err());

        let bad_view = InitConfigArgs {
            views: vec!["bogus_view".to_owned()],
            scene: PathBuf::from("model.glb"),
            preset: LightingPreset::Studio,
            atlas: None,
            atlas_gap: 0,
            background: None,
            output: None,
            force: false,
            json: false,
        };
        assert!(build_init_config(&bad_view).is_err());

        let zero_atlas = InitConfigArgs {
            atlas: Some(0),
            scene: PathBuf::from("model.glb"),
            preset: LightingPreset::Studio,
            views: Vec::new(),
            atlas_gap: 0,
            background: None,
            output: None,
            force: false,
            json: false,
        };
        assert!(build_init_config(&zero_atlas).is_err());
    }

    #[test]
    fn init_config_output_writes_atomically_and_guards_overwrite() {
        let parsed =
            Cli::try_parse_from(["look", "init-config", "-o", "job.yaml", "--force", "--json"])
                .unwrap();
        match parsed.command {
            Command::InitConfig(args) => {
                assert_eq!(args.output, Some(PathBuf::from("job.yaml")));
                assert!(args.force);
                assert!(args.json);
            }
            _ => panic!("expected init-config command"),
        }
        assert!(Cli::try_parse_from(["look", "init-config", "--force"]).is_err());

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("starter.yaml");
        let first = InitConfigArgs {
            scene: PathBuf::from("part.glb"),
            preset: LightingPreset::Studio,
            views: vec!["hero4".to_owned()],
            atlas: Some(2),
            atlas_gap: 4,
            background: None,
            output: Some(target.clone()),
            force: false,
            json: false,
        };
        let (yaml_first, _) = build_init_config(&first).unwrap();
        write_file_atomic(&target, yaml_first.as_bytes(), false).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), yaml_first);
        let validated = NormalizedConfig::from_yaml(&target).unwrap();
        assert_eq!(validated.render.atlas_gap, 4);

        // Refuses overwrite without --force and keeps original file intact.
        assert!(write_file_atomic(&target, b"replacement", false).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), yaml_first);

        // Overwrites cleanly when --force is true.
        write_file_atomic(&target, b"replacement", true).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "replacement");
    }

    #[test]
    fn presets_section_filter_covers_all_sections_and_rejects_unknown() {
        let catalog = preset_catalog();
        for &section in PresetSection::ALL {
            let name = section.name();
            let parsed =
                Cli::try_parse_from(["look", "presets", "--section", name, "--json"]).unwrap();
            match parsed.command {
                Command::Presets(args) => {
                    assert_eq!(args.section.as_deref(), Some(name));
                    assert!(args.json);
                }
                _ => panic!("expected presets command"),
            }
            assert_eq!(PresetSection::parse(name).unwrap(), section);
            assert_eq!(
                PresetSection::parse(&name.to_ascii_uppercase()).unwrap(),
                section
            );
            let json_a = presets_section_json(&catalog, section);
            let json_b = presets_section_json(&catalog, section);
            assert_eq!(json_a, json_b);
            assert_eq!(json_a["status"], "ok");
            assert_eq!(json_a["section"], name);

            let human_a = format_presets_section_human(&catalog, section);
            let human_b = format_presets_section_human(&catalog, section);
            assert_eq!(human_a, human_b);
            assert!(!human_a.is_empty());
        }
        assert_eq!(
            PresetSection::parse("view_groups").unwrap(),
            PresetSection::ViewGroups
        );
        assert!(PresetSection::parse("bogus").is_err());

        // Omitted --section preserves exact default full catalog output.
        let default_cli = Cli::try_parse_from(["look", "presets"]).unwrap();
        match default_cli.command {
            Command::Presets(args) => {
                assert!(args.section.is_none());
                assert!(!args.json);
            }
            _ => panic!("expected presets command"),
        }
        let full = format_presets_human(&catalog);
        assert!(full.contains("lighting presets:\n"));
        assert!(full.contains("views:\n"));
        assert!(full.contains("view groups:\n"));
        assert!(full.contains("sheets:\n"));
        assert!(full.contains("background palettes:\n"));
    }

    #[test]
    fn config_schema_is_deterministic_and_matches_single_owner_constants() {
        let args = vec![OsString::from("look"), OsString::from("config-schema")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "config-schema", "--json"]).unwrap();
        match parsed.command {
            Command::ConfigSchema(schema_args) => assert!(schema_args.json),
            _ => panic!("expected config-schema command"),
        }

        let first = config_schema();
        let second = config_schema();
        let json_a = serde_json::to_string_pretty(&first).unwrap();
        let json_b = serde_json::to_string_pretty(&second).unwrap();
        assert_eq!(json_a, json_b);
        let human_a = format_config_schema_human(&first);
        let human_b = format_config_schema_human(&second);
        assert_eq!(human_a, human_b);

        assert_eq!(first.config_version, CONFIG_VERSION);
        assert!(first.deny_unknown_fields);
        assert_eq!(first.bounds.max_atlas_gap, MAX_ATLAS_GAP);
        assert_eq!(first.bounds.max_framing_padding, MAX_FRAMING_PADDING);
        assert_eq!(first.bounds.max_turntable_count, MAX_TURNTABLE_COUNT);
        assert_eq!(first.enums.view_groups, VIEW_GROUP_NAMES);
        let expected_palettes: Vec<&str> = BACKGROUND_PALETTES.iter().map(|(id, _)| *id).collect();
        assert_eq!(first.enums.background_palettes, expected_palettes);
        assert!(human_a.contains(&format!("max_atlas_gap={MAX_ATLAS_GAP}")));
        assert!(human_a.contains("view_groups: turnaround,ortho6,hero4,cardinal"));
        for section in &first.sections {
            assert!(section.deny_unknown_fields);
            assert!(human_a.contains(&format!("  {} (deny_unknown_fields=true):", section.name)));
        }
    }

    #[test]
    fn diff_config_detects_exact_field_differences_and_identical_configs() {
        let args = vec![
            OsString::from("look"),
            OsString::from("diff-config"),
            OsString::from("a.yaml"),
            OsString::from("b.yaml"),
        ];
        assert!(!should_imply_render(&args));

        let parsed =
            Cli::try_parse_from(["look", "diff-config", "a.yaml", "b.yaml", "--json"]).unwrap();
        match parsed.command {
            Command::DiffConfig(diff) => {
                assert_eq!(diff.left, PathBuf::from("a.yaml"));
                assert_eq!(diff.right, PathBuf::from("b.yaml"));
                assert!(diff.json);
            }
            _ => panic!("expected diff-config command"),
        }

        let yaml_a = br#"
version: 1
scene:
  source: model.glb
render:
  background: studio
  atlas_columns: 2
  atlas_gap: 4
sheet: contact
"#;
        let yaml_b = br#"
version: 1
scene:
  source: model.glb
render:
  background: paper
  atlas_columns: 2
  atlas_gap: 12
sheet: contact
"#;
        let plan_a =
            build_render_plan(&NormalizedConfig::from_yaml_bytes(yaml_a, Path::new(".")).unwrap())
                .unwrap();
        let plan_b =
            build_render_plan(&NormalizedConfig::from_yaml_bytes(yaml_b, Path::new(".")).unwrap())
                .unwrap();

        let same =
            diff_render_plans(Path::new("a.yaml"), &plan_a, Path::new("a.yaml"), &plan_a).unwrap();
        assert!(same.identical);
        assert!(same.differences.is_empty());
        assert_eq!(format_config_diff_human(&same), "identical\n");

        let diff_a =
            diff_render_plans(Path::new("a.yaml"), &plan_a, Path::new("b.yaml"), &plan_b).unwrap();
        let diff_b =
            diff_render_plans(Path::new("a.yaml"), &plan_a, Path::new("b.yaml"), &plan_b).unwrap();
        assert!(!diff_a.identical);
        assert_eq!(diff_a, diff_b);
        let fields: Vec<&str> = diff_a
            .differences
            .iter()
            .map(|entry| entry.field.as_str())
            .collect();
        assert!(fields.contains(&"background"));
        assert!(fields.contains(&"atlas.gap"));
        assert!(fields.contains(&"atlas.width"));
        assert!(fields.contains(&"atlas.height"));
        assert!(format_config_diff_human(&diff_a).contains("diff background:"));

        let bad_yaml = b"version: 99\n";
        assert!(NormalizedConfig::from_yaml_bytes(bad_yaml, Path::new(".")).is_err());
    }

    #[test]
    fn explain_config_reports_yaml_vs_default_sources_deterministically() {
        let args = vec![
            OsString::from("look"),
            OsString::from("explain-config"),
            OsString::from("job.yaml"),
        ];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "explain-config", "job.yaml", "--json"]).unwrap();
        match parsed.command {
            Command::ExplainConfig(explain) => {
                assert_eq!(explain.config, PathBuf::from("job.yaml"));
                assert!(explain.json);
            }
            _ => panic!("expected explain-config command"),
        }

        let yaml = br#"
version: 1
scene:
  source: part.glb
render:
  background: studio
  atlas_gap: 8
lighting:
  preset: blueprint
sheet: contact
"#;
        let cfg = NormalizedConfig::from_yaml_bytes(yaml, Path::new(".")).unwrap();
        let report_a = explain_normalized_config(Path::new("job.yaml"), &cfg).unwrap();
        let report_b = explain_normalized_config(Path::new("job.yaml"), &cfg).unwrap();
        assert_eq!(report_a, report_b);
        assert_eq!(report_a.status, "ok");

        assert_eq!(report_a.fields["scene.source"].source, "yaml");
        assert_eq!(report_a.fields["scene.up_axis"].source, "default");
        assert_eq!(report_a.fields["render.background"].source, "yaml");
        assert_eq!(report_a.fields["render.atlas_gap"].source, "yaml");
        assert_eq!(report_a.fields["render.padding"].source, "default");
        assert_eq!(report_a.fields["lighting.preset"].source, "yaml");
        assert_eq!(report_a.fields["lighting.ambient"].source, "default");
        assert_eq!(report_a.fields["output.naming"].source, "default");
        assert_eq!(report_a.fields["views"].source, "yaml");

        let human = format_explain_config_human(&report_a);
        assert!(human.contains("render.background: \"studio\" [yaml]"));
        assert!(human.contains("render.padding: 0.0 [default]"));
        let keys: Vec<&String> = report_a.fields.keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);

        let bad_yaml = b"version: 1\nscene:\n  source: part.glb\nextra: true\n";
        assert!(NormalizedConfig::from_yaml_bytes(bad_yaml, Path::new(".")).is_err());
    }

    #[test]
    fn list_views_is_deterministic_and_matches_single_owner_tables() {
        let args = vec![OsString::from("look"), OsString::from("list-views")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "list-views", "--json"]).unwrap();
        match parsed.command {
            Command::ListViews(lv) => assert!(lv.json),
            _ => panic!("expected list-views command"),
        }

        let catalog = preset_catalog();
        let json_a = list_views_json(&catalog);
        let json_b = list_views_json(&preset_catalog());
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["status"], "ok");
        assert_eq!(
            json_a["views"].as_array().unwrap().len(),
            NamedView::ALL.len()
        );
        assert_eq!(
            json_a["view_groups"].as_array().unwrap().len(),
            crate::config::VIEW_GROUP_NAMES.len()
        );

        let human_a = format_list_views_human(&catalog);
        let human_b = format_list_views_human(&catalog);
        assert_eq!(human_a, human_b);
        assert!(human_a.contains("views:\n"));
        assert!(human_a.contains("view groups:\n"));
        for group in &catalog.view_groups {
            let line = format!("  {} (views={})", group.id, group.views.join(","));
            assert!(human_a.contains(&line));
        }
    }

    #[test]
    fn list_backgrounds_is_deterministic_and_matches_single_owner_tables() {
        let args = vec![OsString::from("look"), OsString::from("list-backgrounds")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "list-backgrounds", "--json"]).unwrap();
        match parsed.command {
            Command::ListBackgrounds(lb) => assert!(lb.json),
            _ => panic!("expected list-backgrounds command"),
        }

        let catalog = preset_catalog();
        let json_a = list_backgrounds_json(&catalog);
        let json_b = list_backgrounds_json(&preset_catalog());
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["status"], "ok");
        assert_eq!(json_a["section"], "backgrounds");
        assert_eq!(
            json_a["background_palettes"].as_array().unwrap().len(),
            BACKGROUND_PALETTES.len()
        );
        assert_eq!(
            json_a["named_backgrounds"].as_array().unwrap().len(),
            NAMED_BACKGROUNDS.len()
        );

        let human_a = format_list_backgrounds_human(&catalog);
        let human_b = format_list_backgrounds_human(&catalog);
        assert_eq!(human_a, human_b);
        assert!(human_a.contains("background palettes:\n"));
        for &(id, hex) in BACKGROUND_PALETTES {
            assert!(human_a.contains(&format!("  {id} ({hex})")));
        }
    }

    #[test]
    fn list_lighting_is_deterministic_and_matches_single_owner_tables() {
        let args = vec![OsString::from("look"), OsString::from("list-lighting")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "list-lighting", "--json"]).unwrap();
        match parsed.command {
            Command::ListLighting(ll) => assert!(ll.json),
            _ => panic!("expected list-lighting command"),
        }

        let catalog = preset_catalog();
        let json_a = list_lighting_json(&catalog);
        let json_b = list_lighting_json(&preset_catalog());
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["status"], "ok");
        assert_eq!(json_a["section"], "lighting");
        assert_eq!(
            json_a["lighting_presets"].as_array().unwrap().len(),
            LightingPreset::ALL.len()
        );

        let human_a = format_list_lighting_human(&catalog);
        let human_b = format_list_lighting_human(&catalog);
        assert_eq!(human_a, human_b);
        assert!(human_a.contains("lighting presets:\n"));
        for preset in LightingPreset::ALL {
            assert!(human_a.contains(&format!("  {} (", preset.cli_name())));
        }
    }

    #[test]
    fn list_materials_is_deterministic_and_matches_single_owner_tables() {
        let args = vec![OsString::from("look"), OsString::from("list-materials")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "list-materials", "--json"]).unwrap();
        match parsed.command {
            Command::ListMaterials(lm) => assert!(lm.json),
            _ => panic!("expected list-materials command"),
        }

        let catalog = preset_catalog();
        let json_a = list_materials_json(&catalog);
        let json_b = list_materials_json(&preset_catalog());
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["status"], "ok");
        assert_eq!(json_a["section"], "materials");
        assert_eq!(
            json_a["materials"],
            serde_json::json!(["technical", "source"])
        );

        let human_a = format_list_materials_human(&catalog);
        let human_b = format_list_materials_human(&catalog);
        assert_eq!(human_a, human_b);
        assert_eq!(human_a, "materials:\n  technical\n  source\n");
    }

    #[test]
    fn merge_config_deep_merges_validates_and_writes_atomically() {
        let args = vec![
            OsString::from("look"),
            OsString::from("merge-config"),
            OsString::from("base.yaml"),
            OsString::from("override.yaml"),
        ];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from([
            "look",
            "merge-config",
            "base.yaml",
            "override.yaml",
            "-o",
            "merged.yaml",
            "--force",
            "--json",
        ])
        .unwrap();
        match parsed.command {
            Command::MergeConfig(mc) => {
                assert_eq!(mc.base, PathBuf::from("base.yaml"));
                assert_eq!(mc.override_config, PathBuf::from("override.yaml"));
                assert_eq!(mc.output, Some(PathBuf::from("merged.yaml")));
                assert!(mc.force);
                assert!(mc.json);
            }
            _ => panic!("expected merge-config command"),
        }
        assert!(
            Cli::try_parse_from(["look", "merge-config", "a.yaml", "b.yaml", "--force"]).is_err()
        );

        let base_yaml = br#"
version: 1
scene:
  source: model.glb
render:
  background: studio
  atlas_columns: 2
  atlas_gap: 4
lighting:
  preset: studio
sheet: contact
"#;
        let override_yaml = br#"
render:
  atlas_gap: 12
lighting:
  preset: blueprint
"#;
        let (yaml_a, plan_a) =
            merge_config_bytes(base_yaml, override_yaml, Path::new(".")).unwrap();
        let (yaml_b, plan_b) =
            merge_config_bytes(base_yaml, override_yaml, Path::new(".")).unwrap();
        assert_eq!(yaml_a, yaml_b);
        assert_eq!(
            serde_json::to_string_pretty(&plan_a).unwrap(),
            serde_json::to_string_pretty(&plan_b).unwrap()
        );
        // Preserves base keys while overriding nested keys.
        assert_eq!(plan_a.background, "studio");
        assert_eq!(plan_a.preset, LightingPreset::Blueprint);
        assert_eq!(plan_a.atlas.as_ref().unwrap().gap, 12);

        // Rejects non-mapping YAML inputs cleanly.
        assert!(merge_config_bytes(b"- item\n", override_yaml, Path::new(".")).is_err());
        assert!(merge_config_bytes(base_yaml, b"42\n", Path::new(".")).is_err());

        // Rejects unknown fields via NormalizedConfig::from_yaml_bytes.
        assert!(merge_config_bytes(base_yaml, b"unknown_key: true\n", Path::new(".")).is_err());

        // Atomic write + overwrite refusal without --force + --force overwrite.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("merged.yaml");
        write_file_atomic(&target, yaml_a.as_bytes(), false).unwrap();
        assert!(NormalizedConfig::from_yaml(&target).is_ok());
        assert!(write_file_atomic(&target, b"new", false).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), yaml_a);
        write_file_atomic(&target, b"new", true).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    }

    #[test]
    fn normalize_config_canonicalizes_validates_and_writes_atomically() {
        let args = vec![
            OsString::from("look"),
            OsString::from("normalize-config"),
            OsString::from("job.yaml"),
        ];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from([
            "look",
            "normalize-config",
            "job.yaml",
            "-o",
            "out.yaml",
            "--force",
            "--json",
        ])
        .unwrap();
        match parsed.command {
            Command::NormalizeConfig(nc) => {
                assert_eq!(nc.config, PathBuf::from("job.yaml"));
                assert_eq!(nc.output, Some(PathBuf::from("out.yaml")));
                assert!(nc.force);
                assert!(nc.json);
            }
            _ => panic!("expected normalize-config command"),
        }
        assert!(Cli::try_parse_from(["look", "normalize-config", "job.yaml", "--force"]).is_err());

        let raw = br#"
version: 1
scene:
  source: model.glb
sheet: contact
render:
  atlas_gap: 8
  padding: 0.2
"#;
        let (yaml_a, plan_a) = normalize_config_bytes(raw, Path::new(".")).unwrap();
        let (yaml_b, plan_b) = normalize_config_bytes(raw, Path::new(".")).unwrap();
        assert_eq!(yaml_a, yaml_b);
        assert_eq!(
            serde_json::to_string_pretty(&plan_a).unwrap(),
            serde_json::to_string_pretty(&plan_b).unwrap()
        );
        // Round-trips cleanly with defaults filled and sheet expanded.
        let rt = NormalizedConfig::from_yaml_bytes(yaml_a.as_bytes(), Path::new(".")).unwrap();
        assert_eq!(rt.views.len(), 4);
        assert_eq!(rt.render.atlas_columns, Some(2));
        assert_eq!(rt.render.atlas_gap, 8);
        assert_eq!(rt.render.padding, 0.2);
        assert_eq!(rt.render.resolution, [1024, 1024]);

        // Rejects unknown fields cleanly.
        let bad = b"version: 1\nscene:\n  source: model.glb\nunknown_field: 1\n";
        assert!(normalize_config_bytes(bad, Path::new(".")).is_err());

        // Atomic write + overwrite guard.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("normalized.yaml");
        write_file_atomic(&target, yaml_a.as_bytes(), false).unwrap();
        assert!(NormalizedConfig::from_yaml(&target).is_ok());
        assert!(write_file_atomic(&target, b"overwrite", false).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), yaml_a);
        write_file_atomic(&target, b"overwrite", true).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "overwrite");
    }

    #[test]
    fn capabilities_is_deterministic_and_matches_single_owner_tables() {
        let args = vec![OsString::from("look"), OsString::from("capabilities")];
        assert!(!should_imply_render(&args));

        let parsed = Cli::try_parse_from(["look", "capabilities", "--json"]).unwrap();
        match parsed.command {
            Command::Capabilities(caps) => assert!(caps.json),
            _ => panic!("expected capabilities command"),
        }

        let json_a = capabilities_json();
        let json_b = capabilities_json();
        assert_eq!(json_a, json_b);
        assert_eq!(json_a["status"], "ok");
        assert_eq!(
            json_a["formats"],
            serde_json::json!(SUPPORTED_SCENE_FORMATS)
        );
        assert_eq!(
            json_a["zero_gpu_subcommands"],
            serde_json::json!(ZERO_GPU_SUBCOMMANDS)
        );
        assert_eq!(
            json_a["lighting_presets"].as_array().unwrap().len(),
            LightingPreset::ALL.len()
        );
        assert_eq!(
            json_a["views"].as_array().unwrap().len(),
            NamedView::ALL.len()
        );
        assert_eq!(
            json_a["view_groups"].as_array().unwrap().len(),
            crate::config::VIEW_GROUP_NAMES.len()
        );

        let human_a = format_capabilities_human(&json_a);
        let human_b = format_capabilities_human(&json_b);
        assert_eq!(human_a, human_b);
        assert!(human_a.contains("formats: glb,stl,step,stp\n"));
        assert!(human_a.contains("zero_gpu_subcommands: "));
        for cmd in ZERO_GPU_SUBCOMMANDS {
            let probe = vec![OsString::from("look"), OsString::from(cmd)];
            assert!(!should_imply_render(&probe));
        }
    }
}
