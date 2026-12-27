use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use serde::Serialize;

use crate::{
    cache::MetadataCache,
    camera::{PreparedCamera, prepare_camera},
    config::{
        CONFIG_VERSION, CameraKind, DEFAULT_ORBIT_AZIMUTH_DEGREES,
        DEFAULT_TURNTABLE_ELEVATION_DEGREES, LightingConfig, LightingPreset, MAX_ATLAS_GAP,
        MaterialMode, NamedView, NormalizedConfig, OrbitConfig, OutputConfig, RenderConfig,
        SceneConfig, TurntableConfig, UpAxis, ViewConfig, ViewSheet, apply_framing_padding,
        config_schema, expand_view_tokens, parse_background_color, parse_resolution, parse_vec3,
        preset_catalog, resolve_view_source,
    },
    output::{output_path, write_png},
    renderer::{HardwareFingerprint, Renderer, WgpuRenderer, compute_atlas_layout},
    scene::{SceneStatistics, compile_scene, compile_scene_for_render, prepare_source_textures},
    server,
    timing::Timings,
};

#[derive(Debug, Parser)]
#[command(name = "look", version, about, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    pub fn parse_normalized() -> Self {
        let mut arguments = std::env::args_os().collect::<Vec<_>>();
        if should_imply_render(&arguments) {
            arguments.insert(1, OsString::from("render"));
        }
        Self::parse_from(arguments)
    }
}

fn should_imply_render(arguments: &[OsString]) -> bool {
    let Some(first) = arguments.get(1).and_then(|value| value.to_str()) else {
        return false;
    };
    !first.starts_with('-')
        && !matches!(
            first,
            "render"
                | "run"
                | "validate"
                | "init-config"
                | "config-schema"
                | "diff-config"
                | "explain-config"
                | "merge-config"
                | "normalize-config"
                | "inspect"
                | "doctor"
                | "capabilities"
                | "presets"
                | "list-views"
                | "list-backgrounds"
                | "list-lighting"
                | "list-materials"
                | "persist"
                | "sessions"
                | "close"
                | "server"
                | "ui"
                | "__serve"
                | "help"
                | "version"
        )
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Render one or more views of a GLB or STL.
    Render(Box<RenderArgs>),
    /// Export an interactive HTML 3D viewer with drag & scroll zoom controls.
    Ui(UiArgs),
    /// Execute a declarative YAML render job.
    Run(RunArgs),
    /// Validate a declarative YAML render job without initializing the GPU or opening the model file.
    Validate(ValidateArgs),
    /// Generate a deterministic, schema-valid YAML starter config without initializing the GPU.
    InitConfig(InitConfigArgs),
    /// Emit the deterministic schema of supported YAML config sections, bounds, and enums.
    ConfigSchema(ConfigSchemaArgs),
    /// Compare two YAML render configs and emit deterministic field-level differences.
    DiffConfig(DiffConfigArgs),
    /// Explain each normalized YAML config field's effective value and source (yaml vs default).
    ExplainConfig(ExplainConfigArgs),
    /// Recursively merge a base YAML config with an override YAML config and validate the result.
    MergeConfig(MergeConfigArgs),
    /// Parse, validate, and emit a canonical fully-resolved YAML render config (zero GPU).
    NormalizeConfig(NormalizeConfigArgs),
    /// Inspect geometry and scene statistics without initializing the GPU.
    Inspect(InspectArgs),
    /// Report the selected GPU backend and adapter.
    Doctor(DoctorArgs),
    /// Report supported formats, material modes, presets, views, and zero-GPU subcommands.
    Capabilities(CapabilitiesArgs),
    /// List built-in lighting presets, named views, sheets, and background palettes.
    Presets(PresetsArgs),
    /// List all built-in named views and named view-group tokens (zero GPU).
    ListViews(ListViewsArgs),
    /// List all built-in background palettes and named backgrounds (zero GPU).
    ListBackgrounds(ListBackgroundsArgs),
    /// List all built-in lighting presets and default parameters (zero GPU).
    ListLighting(ListLightingArgs),
    /// List all built-in material modes (zero GPU).
    ListMaterials(ListMaterialsArgs),
    /// Load and GPU-warm a scene in the local session server.
    Persist(PersistArgs),
    /// List live persisted sessions.
    Sessions(SessionsArgs),
    /// Release a persisted scene session.
    Close(CloseArgs),
    /// Inspect or stop the local session server.
    Server(ServerArgs),
    #[command(name = "__serve", hide = true)]
    Serve,
}

#[derive(Debug, Args)]
pub struct RenderArgs {
    #[arg(required_unless_present = "session", conflicts_with = "session")]
    pub scene: Option<PathBuf>,

    /// Render a GPU-resident scene created by `look persist`.
    #[arg(long, conflicts_with = "scene")]
    pub session: Option<String>,

    /// Comma-separated view names or group presets (turnaround, ortho6, hero4, cardinal).
    #[arg(
        long = "views",
        alias = "view",
        value_delimiter = ',',
        conflicts_with_all = ["sheet", "turntable", "azimuth", "elevation"]
    )]
    pub views: Vec<String>,

    /// Named multi-view contact sheet (contact, hero-quad, ortho6, turnaround).
    #[arg(long, value_enum, conflicts_with_all = ["views", "turntable", "azimuth", "elevation"])]
    pub sheet: Option<ViewSheet>,

    /// Generate N evenly spaced turntable sweep views around the Y axis.
    #[arg(long, conflicts_with_all = ["views", "sheet", "azimuth", "elevation"])]
    pub turntable: Option<u32>,

    /// Elevation angle in degrees for `--turntable` views (default: 20).
    #[arg(long, allow_hyphen_values = true, requires = "turntable")]
    pub turntable_elevation: Option<f32>,

    /// Custom orbit camera azimuth angle in degrees around +Y from +Z.
    #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["views", "sheet", "turntable"])]
    pub azimuth: Option<f32>,

    /// Custom orbit camera elevation angle in degrees (-89..=89).
    #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["views", "sheet", "turntable"])]
    pub elevation: Option<f32>,

    #[arg(long, value_enum, default_value = "perspective")]
    pub camera: CameraKind,

    #[arg(long, value_parser = parse_resolution, default_value = "1024x1024")]
    pub resolution: [u32; 2],

    /// Lighting profile: technical, f3d-match, studio, gallery, cad-art, blueprint, clay, anodized, or paper.
    #[arg(long, value_enum, default_value = "technical")]
    pub preset: LightingPreset,

    /// Background color: palette (studio, slate, paper, blueprint, charcoal), named (transparent, white, black), #RRGGBB, or #RRGGBBAA.
    #[arg(long)]
    pub background: Option<String>,

    #[arg(long, default_value = "#b8c0c8")]
    pub base_color: String,

    #[arg(long, value_enum)]
    pub material_mode: Option<MaterialMode>,

    #[arg(long)]
    pub ambient: Option<f32>,

    #[arg(long, value_parser = parse_vec3, default_value = "-1,-2,-3", allow_hyphen_values = true)]
    pub light_direction: [f32; 3],

    #[arg(long)]
    pub light_intensity: Option<f32>,

    #[arg(long, default_value = "#ffffff")]
    pub light_color: String,

    /// Extra fractional framing margin around the fitted subject (0.0..=0.45).
    #[arg(long, default_value_t = 0.0)]
    pub padding: f32,

    #[arg(long)]
    pub antialias: bool,

    /// Pack all requested views into one PNG; optionally specify columns.
    #[arg(long, num_args = 0..=1, default_missing_value = "0")]
    pub atlas: Option<u32>,

    /// Uniform pixel gutter between adjacent atlas tiles (0..=64).
    #[arg(long, default_value_t = 0)]
    pub atlas_gap: u32,

    #[arg(long)]
    pub output: Option<PathBuf>,

    #[arg(long, default_value = "renders")]
    pub output_dir: PathBuf,

    #[arg(long, value_enum, default_value = "y")]
    pub up_axis: UpAxis,

    #[arg(long)]
    pub html: Option<PathBuf>,

    /// Open the interactive HTML viewer in the default browser instead of
    /// rendering a PNG. Applies the lighting, background, and material args.
    #[arg(long, conflicts_with = "session")]
    pub gui: bool,

    /// Report end-to-end wall time, per-stage timings, and peak process
    /// memory in the JSON output (the CI performance booking).
    #[arg(long)]
    pub performance: bool,

    /// Validate config, expand views, and print the render plan without
    /// initializing the GPU or opening the scene file.
    #[arg(long)]
    pub dry_run: bool,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct UiArgs {
    pub scene: PathBuf,

    #[arg(long, short)]
    pub output: Option<PathBuf>,

    #[arg(long, value_enum, default_value = "y")]
    pub up_axis: UpAxis,

    /// Report end-to-end wall time, per-stage timings, and peak process
    /// memory in the JSON output (the CI performance booking).
    #[arg(long)]
    pub performance: bool,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    pub config: PathBuf,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ValidateArgs {
    pub config: PathBuf,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct InitConfigArgs {
    /// Model path placeholder written into `scene.source`.
    #[arg(long, default_value = "model.glb")]
    pub scene: PathBuf,

    /// Lighting profile: technical, f3d-match, studio, gallery, cad-art, blueprint, clay, anodized, or paper.
    #[arg(long, value_enum, default_value = "studio")]
    pub preset: LightingPreset,

    /// Comma-separated view names or group presets (turnaround, ortho6, hero4, cardinal).
    #[arg(long = "views", alias = "view", value_delimiter = ',')]
    pub views: Vec<String>,

    /// Optional atlas column count.
    #[arg(long)]
    pub atlas: Option<u32>,

    /// Uniform pixel gutter between adjacent atlas tiles (0..=64).
    #[arg(long, default_value_t = 0)]
    pub atlas_gap: u32,

    /// Background color override (palette name, named color, #RRGGBB, or #RRGGBBAA).
    #[arg(long)]
    pub background: Option<String>,

    /// Write the starter YAML atomically to this file instead of stdout.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Allow `--output` to overwrite an existing file.
    #[arg(long, requires = "output")]
    pub force: bool,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ConfigSchemaArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct DiffConfigArgs {
    pub left: PathBuf,
    pub right: PathBuf,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ExplainConfigArgs {
    pub config: PathBuf,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MergeConfigArgs {
    pub base: PathBuf,
    pub override_config: PathBuf,

    /// Write the merged YAML atomically to this file instead of stdout.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Allow `--output` to overwrite an existing file.
    #[arg(long, requires = "output")]
    pub force: bool,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct NormalizeConfigArgs {
    pub config: PathBuf,

    /// Write the canonical normalized YAML atomically to this file instead of stdout.
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Allow `--output` to overwrite an existing file.
    #[arg(long, requires = "output")]
    pub force: bool,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct InspectArgs {
    #[arg(required_unless_present = "session", conflicts_with = "session")]
    pub scene: Option<PathBuf>,

    #[arg(long, conflicts_with = "scene")]
    pub session: Option<String>,

    #[arg(long, value_enum, default_value = "y")]
    pub up_axis: UpAxis,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CapabilitiesArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct PresetsArgs {
    /// Filter output to one section: views, view-groups, lighting, materials, backgrounds, or sheets.
    #[arg(long)]
    pub section: Option<String>,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ListViewsArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ListBackgroundsArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ListLightingArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ListMaterialsArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct PersistArgs {
    pub scene: PathBuf,

    #[arg(long, value_enum, default_value = "source")]
    pub material_mode: MaterialMode,

    #[arg(long, value_enum, default_value = "y")]
    pub up_axis: UpAxis,

    /// Idle lifetime in seconds; use `look close` for immediate release.
    #[arg(long, default_value_t = 600)]
    pub ttl: u64,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct SessionsArgs {
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CloseArgs {
    pub session_id: String,

    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ServerArgs {
    #[command(subcommand)]
    pub command: ServerCommand,
}

#[derive(Debug, Subcommand)]
pub enum ServerCommand {
    Status {
        #[arg(long)]
        json: bool,
    },
    Stop {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct CommandResult<'a> {
    status: &'static str,
    scene: SceneResult<'a>,
    renderer: &'a HardwareFingerprint,
    outputs: Vec<OutputResult>,
    timings_ms: Timings,
}

#[derive(Debug, Serialize)]
struct SceneResult<'a> {
    source: &'a Path,
    hash: &'a str,
    statistics: &'a SceneStatistics,
}

#[derive(Debug, Serialize)]
struct OutputResult {
    view: String,
    path: PathBuf,
    width: u32,
    height: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tiles: Vec<crate::renderer::RenderedTile>,
}

pub fn execute_render(args: RenderArgs) -> anyhow::Result<()> {
    let preset = args.preset;
    let f3d_match = preset == LightingPreset::F3dMatch;
    let material_mode = args
        .material_mode
        .unwrap_or_else(|| preset.default_material_mode());
    let output = OutputConfig {
        directory: args.output_dir,
        naming: "{view}.png".to_owned(),
        single_file: args.output,
    };
    let turntable = args.turntable.map(|count| TurntableConfig {
        count,
        elevation_degrees: args
            .turntable_elevation
            .unwrap_or(DEFAULT_TURNTABLE_ELEVATION_DEGREES),
    });
    let orbit = if args.azimuth.is_some() || args.elevation.is_some() {
        Some(OrbitConfig {
            azimuth_degrees: args.azimuth.unwrap_or(DEFAULT_ORBIT_AZIMUTH_DEGREES),
            elevation_degrees: args
                .elevation
                .unwrap_or(DEFAULT_TURNTABLE_ELEVATION_DEGREES),
        })
    } else {
        None
    };
    let named_views =
        if args.sheet.is_some() || turntable.is_some() || orbit.is_some() || !args.views.is_empty()
        {
            expand_view_tokens(&args.views).map_err(anyhow::Error::msg)?
        } else {
            vec![NamedView::Iso]
        };
    let raw_views = named_views
        .into_iter()
        .map(|view| ViewConfig::named(view, args.camera))
        .collect::<Vec<_>>();
    let requested_atlas = args.atlas.map(|columns| {
        if columns == 0 {
            let count = args
                .sheet
                .map(|sheet| sheet.views().len())
                .or_else(|| turntable.map(|cfg| cfg.count as usize))
                .or_else(|| orbit.map(|_| 1))
                .unwrap_or(raw_views.len());
            (count as f32).sqrt().ceil() as u32
        } else {
            columns
        }
    });
    let (mut views, atlas_columns) = resolve_view_source(
        args.sheet,
        turntable,
        orbit,
        raw_views,
        requested_atlas,
        args.camera,
    )?;
    if f3d_match {
        for view in &mut views {
            // F3D 3.5's application default is a 0.9 camera zoom.
            view.padding = 1.0 / 0.9;
        }
    }
    apply_framing_padding(&mut views, args.padding)?;
    let render = RenderConfig {
        resolution: args.resolution,
        background: args
            .background
            .unwrap_or_else(|| preset.default_background().to_owned()),
        base_color: args.base_color,
        material_mode,
        antialias: args.antialias,
        atlas_columns,
        atlas_gap: args.atlas_gap,
        padding: args.padding,
    };
    let lighting = LightingConfig {
        preset,
        ambient: args.ambient.unwrap_or_else(|| preset.default_ambient()),
        direction: args.light_direction,
        intensity: args
            .light_intensity
            .unwrap_or_else(|| preset.default_intensity()),
        color: args.light_color,
    };

    if let Some(session_id) = args.session {
        let result = server::render_session(session_id, render, lighting, views, output)?;
        return print_server_result(result, args.json);
    }
    let scene = args.scene.context("scene path is required")?;
    let config = NormalizedConfig {
        scene: SceneConfig {
            source: scene,
            up_axis: args.up_axis,
            units: None,
        },
        render,
        lighting,
        views,
        output,
    };
    if args.dry_run {
        let plan = build_render_plan(&config)?;
        if args.json {
            println!("{}", serde_json::to_string_pretty(&plan)?);
        } else {
            print!("{}", format_render_plan_human(&plan));
        }
        return Ok(());
    }
    if let Some(html_path) = args.html {
        let mut timings = Timings::default();
        let mut compiled = compile_scene(&config.scene.source, config.scene.up_axis, &mut timings)?;
        prepare_source_textures(&mut compiled, &mut timings)?;
        let html_content = crate::ui::generate_html_viewer(
            &compiled,
            &config.scene.source.display().to_string(),
            &compiled.statistics.clone(),
            &config.lighting,
            &config.render.background,
        )?;
        std::fs::write(&html_path, html_content)
            .with_context(|| format!("failed to write HTML viewer to {}", html_path.display()))?;
    }

    if args.gui {
        let started = std::time::Instant::now();
        let mut timings = Timings::default();
        let mut compiled = compile_scene(&config.scene.source, config.scene.up_axis, &mut timings)?;
        prepare_source_textures(&mut compiled, &mut timings)?;
        let html = crate::ui::generate_html_viewer(
            &compiled,
            &config.scene.source.display().to_string(),
            &compiled.statistics.clone(),
            &config.lighting,
            &config.render.background,
        )?;
        let out_path = config.output.single_file.clone().unwrap_or_else(|| {
            let file_stem = config
                .scene
                .source
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("model");
            PathBuf::from(format!("{file_stem}_viewer.html"))
        });
        std::fs::write(&out_path, html)
            .with_context(|| format!("failed to write HTML viewer to {}", out_path.display()))?;
        open_in_browser(&out_path)?;
        if args.json {
            let mut json_out = serde_json::json!({
                "status": "ok",
                "viewer_path": out_path,
                "scene": config.scene.source,
                "triangles": compiled.instances.iter().map(|inst| compiled.geometries[inst.geometry].indices.len() / 3).sum::<usize>(),
            });
            if args.performance {
                json_out["performance"] = serde_json::json!({
                    "end_to_end_ms": started.elapsed().as_secs_f64() * 1000.0,
                    "peak_rss_bytes": crate::perf::peak_rss_bytes(),
                    "stages_ms": timings,
                });
            }
            println!("{}", serde_json::to_string_pretty(&json_out)?);
        } else {
            println!(
                "Interactive 3D viewer opened in the default browser: {}",
                out_path.display()
            );
        }
        return Ok(());
    }

    config.validate()?;
    let res = execute_config(config, args.json);
    if std::env::var_os("TRUCK_PROBE_TAXONOMY").is_some() {
        truck_meshalgo::print_taxonomy_summary();
    }
    res
}

pub fn execute_ui(args: UiArgs) -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    let mut timings = Timings::default();

    let mut scene = compile_scene(&args.scene, args.up_axis, &mut timings)?;

    prepare_source_textures(&mut scene, &mut timings)?;

    let html = crate::ui::generate_html_viewer(
        &scene,
        &args.scene.display().to_string(),
        &scene.statistics.clone(),
        &crate::config::LightingConfig::default(),
        "#252525",
    )?;

    let out_path = args.output.unwrap_or_else(|| {
        let file_stem = args
            .scene
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        PathBuf::from(format!("{file_stem}_viewer.html"))
    });

    std::fs::write(&out_path, html)
        .with_context(|| format!("failed to write HTML viewer to {}", out_path.display()))?;

    if args.json {
        let mut json_out = serde_json::json!({
            "status": "ok",
            "viewer_path": out_path,
            "scene": args.scene,
            "triangles": scene.instances.iter().map(|inst| scene.geometries[inst.geometry].indices.len() / 3).sum::<usize>(),
        });
        if args.performance {
            json_out["performance"] = serde_json::json!({
                "end_to_end_ms": started.elapsed().as_secs_f64() * 1000.0,
                "peak_rss_bytes": crate::perf::peak_rss_bytes(),
                "stages_ms": timings,
            });
        }
        println!("{}", serde_json::to_string_pretty(&json_out)?);
    } else {
        println!("Interactive 3D viewer written to {}", out_path.display());
    }

    Ok(())
}

pub fn execute_job(args: RunArgs) -> anyhow::Result<()> {
    let config = NormalizedConfig::from_yaml(&args.config)?;
    execute_config(config, args.json)
}

pub fn execute_validate(args: ValidateArgs) -> anyhow::Result<()> {
    let result =
        NormalizedConfig::from_yaml(&args.config).and_then(|config| build_render_plan(&config));
    match result {
        Ok(plan) => {
            if args.json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else {
                print!("{}", format_render_plan_human(&plan));
            }
            Ok(())
        }
        Err(error) => {
            if args.json {
                let payload = serde_json::json!({
                    "status": "error",
                    "config": args.config,
                    "error": format!("{error:#}"),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            }
            Err(error)
        }
    }
}

#[derive(Debug, Serialize)]
struct StarterJobFile {
    version: u32,
    scene: SceneConfig,
    render: RenderConfig,
    lighting: LightingConfig,
    views: Vec<ViewConfig>,
    output: OutputConfig,
}

fn build_init_config(args: &InitConfigArgs) -> anyhow::Result<(String, RenderPlan)> {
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

fn write_file_atomic(path: &Path, contents: &[u8], force: bool) -> anyhow::Result<()> {
    use std::io::Write;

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

pub fn execute_init_config(args: InitConfigArgs) -> anyhow::Result<()> {
    let (yaml, plan) = build_init_config(&args)?;
    if let Some(output_path) = &args.output {
        write_file_atomic(output_path, yaml.as_bytes(), args.force)?;
        if args.json {
            let payload = serde_json::json!({
                "status": "ok",
                "output": output_path,
                "bytes": yaml.len(),
                "plan": plan,
            });
            println!("{}", serde_json::to_string_pretty(&payload)?);
        } else {
            println!("wrote {} ({} bytes)", output_path.display(), yaml.len());
        }
        return Ok(());
    }
    if args.json {
        let payload = serde_json::json!({
            "status": "ok",
            "yaml": yaml,
            "plan": plan,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        print!("{yaml}");
    }
    Ok(())
}

fn format_config_schema_human(schema: &crate::config::ConfigSchema) -> String {
    use std::fmt::Write;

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

pub fn execute_config_schema(args: ConfigSchemaArgs) -> anyhow::Result<()> {
    let schema = config_schema();
    if args.json {
        let payload = serde_json::json!({
            "status": "ok",
            "schema": schema,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        print!("{}", format_config_schema_human(&schema));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ConfigDiffEntry {
    field: String,
    left: serde_json::Value,
    right: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ConfigDiffReport {
    status: &'static str,
    identical: bool,
    left: PathBuf,
    right: PathBuf,
    differences: Vec<ConfigDiffEntry>,
}

fn collect_json_diffs(
    prefix: &str,
    left: &serde_json::Value,
    right: &serde_json::Value,
    out: &mut Vec<ConfigDiffEntry>,
) {
    if left == right {
        return;
    }
    if let (serde_json::Value::Object(lmap), serde_json::Value::Object(rmap)) = (left, right) {
        let mut keys = std::collections::BTreeSet::new();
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

fn diff_render_plans(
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

fn format_config_diff_human(report: &ConfigDiffReport) -> String {
    use std::fmt::Write;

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

/// Returns `Ok(true)` when the two configs are identical (exit 0) and
/// `Ok(false)` when differences were found (exit 1 without stderr error).
pub fn execute_diff_config(args: DiffConfigArgs) -> anyhow::Result<bool> {
    let result = (|| -> anyhow::Result<ConfigDiffReport> {
        let left_cfg = NormalizedConfig::from_yaml(&args.left)?;
        let left_plan = build_render_plan(&left_cfg)?;
        let right_cfg = NormalizedConfig::from_yaml(&args.right)?;
        let right_plan = build_render_plan(&right_cfg)?;
        diff_render_plans(&args.left, &left_plan, &args.right, &right_plan)
    })();
    match result {
        Ok(report) => {
            if args.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", format_config_diff_human(&report));
            }
            Ok(report.identical)
        }
        Err(error) => {
            if args.json {
                let payload = serde_json::json!({
                    "status": "error",
                    "left": args.left,
                    "right": args.right,
                    "error": format!("{error:#}"),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            }
            Err(error)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ExplainFieldEntry {
    value: serde_json::Value,
    source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ExplainConfigReport {
    status: &'static str,
    config: PathBuf,
    fields: std::collections::BTreeMap<String, ExplainFieldEntry>,
}

fn insert_explained_section(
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

fn explain_normalized_config(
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

fn format_explain_config_human(report: &ExplainConfigReport) -> String {
    use std::fmt::Write;

    let mut out = String::new();
    let _ = writeln!(out, "config: {}", report.config.display());
    for (field, entry) in &report.fields {
        let _ = writeln!(out, "  {field}: {} [{}]", entry.value, entry.source);
    }
    out
}

pub fn execute_explain_config(args: ExplainConfigArgs) -> anyhow::Result<()> {
    let result = NormalizedConfig::from_yaml(&args.config)
        .and_then(|config| explain_normalized_config(&args.config, &config));
    match result {
        Ok(report) => {
            if args.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", format_explain_config_human(&report));
            }
            Ok(())
        }
        Err(error) => {
            if args.json {
                let payload = serde_json::json!({
                    "status": "error",
                    "config": args.config,
                    "error": format!("{error:#}"),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            }
            Err(error)
        }
    }
}

fn merge_yaml_mappings(base: &mut serde_yaml::Value, overlay: serde_yaml::Value) {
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

fn merge_config_bytes(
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

pub fn execute_merge_config(args: MergeConfigArgs) -> anyhow::Result<()> {
    let result = (|| -> anyhow::Result<(String, RenderPlan)> {
        let base_bytes = std::fs::read(&args.base)
            .with_context(|| format!("failed to read base config '{}'", args.base.display()))?;
        let override_bytes = std::fs::read(&args.override_config).with_context(|| {
            format!(
                "failed to read override config '{}'",
                args.override_config.display()
            )
        })?;
        let base_dir = args.base.parent().unwrap_or_else(|| Path::new("."));
        let (yaml, plan) = merge_config_bytes(&base_bytes, &override_bytes, base_dir)?;
        if let Some(output_path) = &args.output {
            write_file_atomic(output_path, yaml.as_bytes(), args.force)?;
        }
        Ok((yaml, plan))
    })();
    match result {
        Ok((yaml, plan)) => {
            if let Some(output_path) = &args.output {
                if args.json {
                    let payload = serde_json::json!({
                        "status": "ok",
                        "output": output_path,
                        "bytes": yaml.len(),
                        "plan": plan,
                    });
                    println!("{}", serde_json::to_string_pretty(&payload)?);
                } else {
                    println!("wrote {} ({} bytes)", output_path.display(), yaml.len());
                }
            } else if args.json {
                let payload = serde_json::json!({
                    "status": "ok",
                    "yaml": yaml,
                    "plan": plan,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!("{yaml}");
            }
            Ok(())
        }
        Err(error) => {
            if args.json {
                let payload = serde_json::json!({
                    "status": "error",
                    "base": args.base,
                    "override_config": args.override_config,
                    "error": format!("{error:#}"),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            }
            Err(error)
        }
    }
}

fn normalize_config_bytes(bytes: &[u8], base_dir: &Path) -> anyhow::Result<(String, RenderPlan)> {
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

pub fn execute_normalize_config(args: NormalizeConfigArgs) -> anyhow::Result<()> {
    let result = (|| -> anyhow::Result<(String, RenderPlan)> {
        let bytes = std::fs::read(&args.config)
            .with_context(|| format!("failed to read configuration '{}'", args.config.display()))?;
        let base_dir = args.config.parent().unwrap_or_else(|| Path::new("."));
        let (yaml, plan) = normalize_config_bytes(&bytes, base_dir)?;
        if let Some(output_path) = &args.output {
            write_file_atomic(output_path, yaml.as_bytes(), args.force)?;
        }
        Ok((yaml, plan))
    })();
    match result {
        Ok((yaml, plan)) => {
            if let Some(output_path) = &args.output {
                if args.json {
                    let payload = serde_json::json!({
                        "status": "ok",
                        "output": output_path,
                        "bytes": yaml.len(),
                        "plan": plan,
                    });
                    println!("{}", serde_json::to_string_pretty(&payload)?);
                } else {
                    println!("wrote {} ({} bytes)", output_path.display(), yaml.len());
                }
            } else if args.json {
                let payload = serde_json::json!({
                    "status": "ok",
                    "yaml": yaml,
                    "plan": plan,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!("{yaml}");
            }
            Ok(())
        }
        Err(error) => {
            if args.json {
                let payload = serde_json::json!({
                    "status": "error",
                    "config": args.config,
                    "error": format!("{error:#}"),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            }
            Err(error)
        }
    }
}

pub fn execute_inspect(args: InspectArgs) -> anyhow::Result<()> {
    if let Some(session_id) = args.session {
        let result = server::inspect_session(session_id)?;
        return print_server_result(result, args.json);
    }
    let scene_path = args.scene.context("scene path is required")?;
    require_supported_scene(&scene_path)?;
    let mut timings = Timings::default();
    let cache = MetadataCache::platform_default();
    let cache_started = Instant::now();
    let cached = cache
        .as_ref()
        .and_then(|cache| cache.load(&scene_path, args.up_axis).ok().flatten());
    timings.record("cache_lookup", cache_started.elapsed());
    if let Some(cached) = cached {
        if args.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "status": "ok",
                    "cache": "hit",
                    "source": scene_path,
                    "hash": cached.source_hash,
                    "statistics": cached.statistics,
                    "timings_ms": timings,
                }))?
            );
        } else {
            print_inspection(&scene_path, &cached.source_hash, &cached.statistics, true);
        }
        return Ok(());
    }
    let scene = compile_scene(&scene_path, args.up_axis, &mut timings)?;
    if let Some(cache) = cache {
        let _ = cache.store(
            &scene_path,
            args.up_axis,
            &scene.source_hash,
            &scene.statistics,
        );
    }
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "status": "ok",
                "cache": "miss",
                "source": scene_path,
                "hash": scene.source_hash,
                "statistics": scene.statistics,
                "timings_ms": timings,
            }))?
        );
    } else {
        print_inspection(&scene_path, &scene.source_hash, &scene.statistics, false);
    }
    Ok(())
}

pub fn execute_persist(args: PersistArgs) -> anyhow::Result<()> {
    require_supported_scene(&args.scene)?;
    let result = server::persist_session(args.scene, args.up_axis, args.material_mode, args.ttl)?;
    print_server_result(result, args.json)
}

pub fn execute_sessions(args: SessionsArgs) -> anyhow::Result<()> {
    print_server_result(server::list_sessions()?, args.json)
}

pub fn execute_close(args: CloseArgs) -> anyhow::Result<()> {
    print_server_result(server::close_session(args.session_id)?, args.json)
}

pub fn execute_server_command(args: ServerArgs) -> anyhow::Result<()> {
    match args.command {
        ServerCommand::Status { json } => print_server_result(server::server_status()?, json),
        ServerCommand::Stop { json } => print_server_result(server::stop_server()?, json),
    }
}

pub fn execute_server_daemon() -> anyhow::Result<()> {
    server::run_server()
}

fn print_server_result(result: serde_json::Value, json: bool) -> anyhow::Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "status": "ok",
                "result": result,
            }))?
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&result)?);
    }
    Ok(())
}

const SUPPORTED_SCENE_FORMATS: [&str; 4] = ["glb", "stl", "step", "stp"];

const ZERO_GPU_SUBCOMMANDS: [&str; 14] = [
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

fn capabilities_json() -> serde_json::Value {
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

fn format_capabilities_human(caps: &serde_json::Value) -> String {
    use std::fmt::Write;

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

pub fn execute_capabilities(args: CapabilitiesArgs) -> anyhow::Result<()> {
    let caps = capabilities_json();
    if args.json {
        println!("{}", serde_json::to_string_pretty(&caps)?);
    } else {
        print!("{}", format_capabilities_human(&caps));
    }
    Ok(())
}

pub fn execute_doctor(args: DoctorArgs) -> anyhow::Result<()> {
    let renderer = WgpuRenderer::new()?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "status": "ok",
                "renderer": renderer.fingerprint(),
                "timings_ms": renderer.initialization_timings(),
            }))?
        );
    } else {
        let fingerprint = renderer.fingerprint();
        println!("backend: {}", fingerprint.backend);
        println!("adapter: {}", fingerprint.adapter);
        println!("driver: {} {}", fingerprint.driver, fingerprint.driver_info);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresetSection {
    Views,
    ViewGroups,
    Lighting,
    Materials,
    Backgrounds,
    Sheets,
}

impl PresetSection {
    const ALL: &'static [Self] = &[
        Self::Views,
        Self::ViewGroups,
        Self::Lighting,
        Self::Materials,
        Self::Backgrounds,
        Self::Sheets,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Views => "views",
            Self::ViewGroups => "view-groups",
            Self::Lighting => "lighting",
            Self::Materials => "materials",
            Self::Backgrounds => "backgrounds",
            Self::Sheets => "sheets",
        }
    }

    fn parse(value: &str) -> anyhow::Result<Self> {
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

fn presets_section_json(
    catalog: &crate::config::PresetCatalog,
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

fn format_presets_section_human(
    catalog: &crate::config::PresetCatalog,
    section: PresetSection,
) -> String {
    use std::fmt::Write;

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

fn list_views_json(catalog: &crate::config::PresetCatalog) -> serde_json::Value {
    serde_json::json!({
        "status": "ok",
        "views": catalog.views,
        "view_groups": catalog.view_groups,
    })
}

fn format_list_views_human(catalog: &crate::config::PresetCatalog) -> String {
    let mut out = String::new();
    out.push_str(&format_presets_section_human(catalog, PresetSection::Views));
    out.push_str(&format_presets_section_human(
        catalog,
        PresetSection::ViewGroups,
    ));
    out
}

pub fn execute_list_views(args: ListViewsArgs) -> anyhow::Result<()> {
    let catalog = preset_catalog();
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&list_views_json(&catalog))?
        );
    } else {
        print!("{}", format_list_views_human(&catalog));
    }
    Ok(())
}

fn list_backgrounds_json(catalog: &crate::config::PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Backgrounds)
}

fn format_list_backgrounds_human(catalog: &crate::config::PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Backgrounds)
}

pub fn execute_list_backgrounds(args: ListBackgroundsArgs) -> anyhow::Result<()> {
    let catalog = preset_catalog();
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&list_backgrounds_json(&catalog))?
        );
    } else {
        print!("{}", format_list_backgrounds_human(&catalog));
    }
    Ok(())
}

fn list_lighting_json(catalog: &crate::config::PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Lighting)
}

fn format_list_lighting_human(catalog: &crate::config::PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Lighting)
}

pub fn execute_list_lighting(args: ListLightingArgs) -> anyhow::Result<()> {
    let catalog = preset_catalog();
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&list_lighting_json(&catalog))?
        );
    } else {
        print!("{}", format_list_lighting_human(&catalog));
    }
    Ok(())
}

fn list_materials_json(catalog: &crate::config::PresetCatalog) -> serde_json::Value {
    presets_section_json(catalog, PresetSection::Materials)
}

fn format_list_materials_human(catalog: &crate::config::PresetCatalog) -> String {
    format_presets_section_human(catalog, PresetSection::Materials)
}

pub fn execute_list_materials(args: ListMaterialsArgs) -> anyhow::Result<()> {
    let catalog = preset_catalog();
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&list_materials_json(&catalog))?
        );
    } else {
        print!("{}", format_list_materials_human(&catalog));
    }
    Ok(())
}

pub fn execute_presets(args: PresetsArgs) -> anyhow::Result<()> {
    let catalog = preset_catalog();
    if let Some(raw_section) = args.section {
        let section = match PresetSection::parse(&raw_section) {
            Ok(section) => section,
            Err(error) => {
                if args.json {
                    let payload = serde_json::json!({
                        "status": "error",
                        "section": raw_section,
                        "error": format!("{error:#}"),
                    });
                    println!("{}", serde_json::to_string_pretty(&payload)?);
                }
                return Err(error);
            }
        };
        if args.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&presets_section_json(&catalog, section))?
            );
        } else {
            print!("{}", format_presets_section_human(&catalog, section));
        }
        return Ok(());
    }
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "status": "ok",
                "catalog": catalog,
            }))?
        );
    } else {
        print!("{}", format_presets_human(&catalog));
    }
    Ok(())
}

fn format_presets_human(catalog: &crate::config::PresetCatalog) -> String {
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
struct AtlasPlan {
    columns: u32,
    rows: u32,
    width: u32,
    height: u32,
    gap: u32,
    tiles: Vec<crate::renderer::RenderedTile>,
}

#[derive(Debug, Clone, Serialize)]
struct RenderPlan {
    status: &'static str,
    dry_run: bool,
    scene: PathBuf,
    resolution: [u32; 2],
    background: String,
    material_mode: MaterialMode,
    preset: LightingPreset,
    padding: f32,
    views: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    atlas: Option<AtlasPlan>,
}

fn build_render_plan(config: &NormalizedConfig) -> anyhow::Result<RenderPlan> {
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

fn format_render_plan_human(plan: &RenderPlan) -> String {
    use std::fmt::Write;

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

fn execute_config(config: NormalizedConfig, json: bool) -> anyhow::Result<()> {
    require_supported_scene(&config.scene.source)?;
    let total_started = Instant::now();
    let renderer_thread = std::thread::spawn(WgpuRenderer::new);
    let mut timings = Timings::default();
    let mut scene = compile_scene_for_render(
        &config.scene.source,
        config.scene.up_axis,
        config.render.material_mode,
        &mut timings,
    )?;
    if config.render.material_mode == MaterialMode::Source {
        prepare_source_textures(&mut scene, &mut timings)?;
    }
    if let Some(cache) = MetadataCache::platform_default() {
        let cache_started = Instant::now();
        let _ = cache.store(
            &config.scene.source,
            config.scene.up_axis,
            &scene.source_hash,
            &scene.statistics,
        );
        timings.record("cache_store", cache_started.elapsed());
    }
    let cameras = timings.measure("camera", || {
        config
            .views
            .iter()
            .map(|view| prepare_camera(view, &scene.bounds, config.render.resolution))
            .collect::<Vec<PreparedCamera>>()
    });

    let join_started = Instant::now();
    let mut renderer = renderer_thread
        .join()
        .map_err(|_| anyhow::anyhow!("GPU initialization thread panicked"))??;
    timings.record("gpu_init_join_wait", join_started.elapsed());
    timings.merge(renderer.initialization_timings());
    let mut batch = renderer.render_views(&scene, &cameras, &config.render, &config.lighting)?;
    timings.merge(&batch.timings);

    let encode_started = Instant::now();
    let view_count = batch.images.len();
    let jobs = batch
        .images
        .drain(..)
        .map(|image| {
            let path = output_path(&config.output, &image.view, view_count);
            (image, path)
        })
        .collect::<Vec<_>>();
    let outputs = if jobs.len() <= 1 {
        jobs.into_iter()
            .map(|(image, path)| encode_output(image, path))
            .collect::<anyhow::Result<Vec<_>>>()?
    } else {
        std::thread::scope(|scope| {
            jobs.into_iter()
                .map(|(image, path)| scope.spawn(move || encode_output(image, path)))
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .map_err(|_| anyhow::anyhow!("PNG encoder thread panicked"))?
                })
                .collect::<anyhow::Result<Vec<_>>>()
        })?
    };
    timings.record("png_encode_write", encode_started.elapsed());
    timings.record("total", total_started.elapsed());

    let result = CommandResult {
        status: "ok",
        scene: SceneResult {
            source: &config.scene.source,
            hash: &scene.source_hash,
            statistics: &scene.statistics,
        },
        renderer: renderer.fingerprint(),
        outputs,
        timings_ms: timings,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        for output in &result.outputs {
            println!("{}: {}", output.view, output.path.display());
        }
        println!(
            "{} triangles, {} instances on {} ({})",
            scene.statistics.triangles,
            scene.statistics.instances,
            result.renderer.adapter,
            result.renderer.backend
        );
    }
    Ok(())
}

fn encode_output(
    image: crate::renderer::RenderedImage,
    path: PathBuf,
) -> anyhow::Result<OutputResult> {
    write_png(&path, &image)?;
    Ok(OutputResult {
        view: image.view,
        path,
        width: image.width,
        height: image.height,
        tiles: image.tiles,
    })
}

fn open_in_browser(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        let command = format!("start \"\" \"{}\"", path.display());
        std::process::Command::new("cmd")
            .arg("/C")
            .arg(&command)
            .spawn()
            .with_context(|| format!("failed to open {} in the default browser", path.display()))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .with_context(|| format!("failed to open {} in the default browser", path.display()))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .with_context(|| format!("failed to open {} in the default browser", path.display()))?;
    }
    Ok(())
}

fn require_supported_scene(path: &Path) -> anyhow::Result<()> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if !SUPPORTED_SCENE_FORMATS
        .iter()
        .any(|candidate| extension.eq_ignore_ascii_case(candidate))
    {
        anyhow::bail!(
            "unsupported scene '{}'; expected a GLB, STL, or STEP file",
            path.display()
        );
    }
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("scene '{}' does not exist", path.display()),
        ))
        .with_context(|| "scene validation failed");
    }
    Ok(())
}

fn print_inspection(source: &Path, source_hash: &str, statistics: &SceneStatistics, cached: bool) {
    println!("source: {}", source.display());
    println!("hash: {source_hash}");
    println!("cache: {}", if cached { "hit" } else { "miss" });
    println!("nodes: {}", statistics.nodes);
    println!("mesh primitives: {}", statistics.mesh_primitives);
    println!("unique geometries: {}", statistics.unique_geometries);
    println!("instances: {}", statistics.instances);
    println!("triangles: {}", statistics.triangles);
    println!(
        "bounds: {:?} to {:?}",
        statistics.bounds.min, statistics.bounds.max
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_path_implies_render_command() {
        let args = vec![OsString::from("look"), OsString::from("part.glb")];
        assert!(should_imply_render(&args));
    }

    #[test]
    fn explicit_commands_are_not_rewritten() {
        let args = vec![OsString::from("look"), OsString::from("inspect")];
        assert!(!should_imply_render(&args));
    }

    #[test]
    fn sheet_flag_parses_and_conflicts_with_views() {
        let ok =
            Cli::try_parse_from(["look", "render", "part.glb", "--sheet", "hero-quad"]).unwrap();
        match ok.command {
            Command::Render(args) => {
                assert_eq!(args.sheet, Some(ViewSheet::HeroQuad));
                assert!(args.views.is_empty());
            }
            _ => panic!("expected render command"),
        }
        assert!(
            Cli::try_parse_from([
                "look", "render", "part.glb", "--sheet", "contact", "--views", "front"
            ])
            .is_err()
        );
    }

    #[test]
    fn turntable_flags_parse_and_conflict() {
        let ok = Cli::try_parse_from([
            "look",
            "render",
            "part.glb",
            "--turntable",
            "8",
            "--turntable-elevation",
            "-15.5",
            "--atlas",
            "4",
        ])
        .unwrap();
        match ok.command {
            Command::Render(args) => {
                assert_eq!(args.turntable, Some(8));
                assert_eq!(args.turntable_elevation, Some(-15.5));
                assert_eq!(args.atlas, Some(4));
            }
            _ => panic!("expected render command"),
        }
        assert!(
            Cli::try_parse_from([
                "look",
                "render",
                "part.glb",
                "--turntable",
                "8",
                "--sheet",
                "contact"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "look",
                "render",
                "part.glb",
                "--turntable",
                "8",
                "--views",
                "front"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from(["look", "render", "part.glb", "--turntable-elevation", "15"])
                .is_err()
        );
    }

    #[test]
    fn padding_flag_parses_default_and_explicit() {
        let default_cli = Cli::try_parse_from(["look", "render", "part.glb"]).unwrap();
        match default_cli.command {
            Command::Render(args) => assert_eq!(args.padding, 0.0),
            _ => panic!("expected render command"),
        }
        let padded_cli =
            Cli::try_parse_from(["look", "render", "part.glb", "--padding", "0.25"]).unwrap();
        match padded_cli.command {
            Command::Render(args) => assert_eq!(args.padding, 0.25),
            _ => panic!("expected render command"),
        }
        let gap_cli = Cli::try_parse_from([
            "look",
            "render",
            "part.glb",
            "--atlas",
            "2",
            "--atlas-gap",
            "16",
        ])
        .unwrap();
        match gap_cli.command {
            Command::Render(args) => {
                assert_eq!(args.atlas, Some(2));
                assert_eq!(args.atlas_gap, 16);
            }
            _ => panic!("expected render command"),
        }
    }

    #[test]
    fn presets_command_is_not_rewritten_and_parses() {
        let args = vec![OsString::from("look"), OsString::from("presets")];
        assert!(!should_imply_render(&args));

        let plain = Cli::try_parse_from(["look", "presets"]).unwrap();
        match plain.command {
            Command::Presets(parsed) => assert!(!parsed.json),
            _ => panic!("expected presets command"),
        }
        let json = Cli::try_parse_from(["look", "presets", "--json"]).unwrap();
        match json.command {
            Command::Presets(parsed) => assert!(parsed.json),
            _ => panic!("expected presets command"),
        }
    }

    #[test]
    fn preset_catalog_json_is_deterministic_and_complete() {
        use crate::config::{BACKGROUND_PALETTES, NAMED_BACKGROUNDS};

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
    fn orbit_flags_parse_negative_angles_and_conflict() {
        let ok = Cli::try_parse_from([
            "look",
            "render",
            "part.glb",
            "--azimuth",
            "-45.5",
            "--elevation",
            "-12.0",
            "--padding",
            "0.2",
        ])
        .unwrap();
        match ok.command {
            Command::Render(args) => {
                assert_eq!(args.azimuth, Some(-45.5));
                assert_eq!(args.elevation, Some(-12.0));
                assert_eq!(args.padding, 0.2);
            }
            _ => panic!("expected render command"),
        }
        assert!(
            Cli::try_parse_from([
                "look",
                "render",
                "part.glb",
                "--azimuth",
                "30",
                "--views",
                "front"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "look",
                "render",
                "part.glb",
                "--elevation",
                "15",
                "--sheet",
                "contact"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "look",
                "render",
                "part.glb",
                "--azimuth",
                "30",
                "--turntable",
                "4"
            ])
            .is_err()
        );
    }

    #[test]
    fn views_flag_accepts_group_tokens_and_mixes() {
        let cli = Cli::try_parse_from(["look", "render", "part.glb", "--views", "turnaround,top"])
            .unwrap();
        match cli.command {
            Command::Render(args) => {
                let expanded = expand_view_tokens(&args.views).unwrap();
                let ids: Vec<&str> = expanded.into_iter().map(NamedView::id).collect();
                assert_eq!(ids, vec!["front", "right", "rear", "left", "top"]);
            }
            _ => panic!("expected render command"),
        }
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
        use crate::config::{
            BACKGROUND_PALETTES, MAX_FRAMING_PADDING, MAX_TURNTABLE_COUNT, VIEW_GROUP_NAMES,
        };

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
        use crate::config::{BACKGROUND_PALETTES, NAMED_BACKGROUNDS};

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
