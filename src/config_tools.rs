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
