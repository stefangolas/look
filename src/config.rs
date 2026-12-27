use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum CameraKind {
    Perspective,
    Orthographic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum MaterialMode {
    Technical,
    Source,
}

/// Named lighting/camera profiles. `F3dMatch` is pinned to the default
/// vtkLightKit values used by F3D 3.5 rather than tracking an unspecified
/// future F3D release. `Studio`, `Gallery`, `CadArt`, `Blueprint`, `Clay`,
/// `Anodized`, and `Paper` are deterministic camera-relative five-light rigs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum LightingPreset {
    Technical,
    F3dMatch,
    Studio,
    Gallery,
    CadArt,
    Blueprint,
    Clay,
    Anodized,
    Paper,
}

impl LightingPreset {
    /// Default background color (`#RRGGBB`) for this lighting profile.
    pub const fn default_background(self) -> &'static str {
        match self {
            Self::Technical => "#252525",
            Self::F3dMatch => "#333333",
            Self::Studio => "#1f2329",
            Self::Gallery => "#141416",
            Self::CadArt => "#e8ecf0",
            Self::Blueprint => "#0c2340",
            Self::Clay => "#dcd8d0",
            Self::Anodized => "#12161c",
            Self::Paper => "#f7f5f0",
        }
    }

    /// Default scalar ambient term for this lighting profile.
    pub const fn default_ambient(self) -> f32 {
        match self {
            Self::Technical => 0.35,
            Self::F3dMatch => 0.0,
            Self::Studio => 0.08,
            Self::Gallery => 0.04,
            Self::CadArt => 0.12,
            Self::Blueprint => 0.10,
            Self::Clay => 0.18,
            Self::Anodized => 0.06,
            Self::Paper => 0.14,
        }
    }

    /// Default directional intensity multiplier for this lighting profile.
    pub const fn default_intensity(self) -> f32 {
        match self {
            Self::Technical => 0.85,
            Self::F3dMatch
            | Self::Studio
            | Self::Gallery
            | Self::CadArt
            | Self::Blueprint
            | Self::Clay
            | Self::Anodized
            | Self::Paper => 1.0,
        }
    }

    /// Default material mode when `--material-mode` is omitted on the CLI.
    pub const fn default_material_mode(self) -> MaterialMode {
        match self {
            Self::Technical => MaterialMode::Technical,
            Self::F3dMatch
            | Self::Studio
            | Self::Gallery
            | Self::CadArt
            | Self::Blueprint
            | Self::Clay
            | Self::Anodized
            | Self::Paper => MaterialMode::Source,
        }
    }

    /// All lighting presets in canonical deterministic order.
    pub const ALL: &'static [Self] = &[
        Self::Technical,
        Self::F3dMatch,
        Self::Studio,
        Self::Gallery,
        Self::CadArt,
        Self::Blueprint,
        Self::Clay,
        Self::Anodized,
        Self::Paper,
    ];

    /// Stable snake_case identifier matching YAML serialization.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Technical => "technical",
            Self::F3dMatch => "f3d_match",
            Self::Studio => "studio",
            Self::Gallery => "gallery",
            Self::CadArt => "cad_art",
            Self::Blueprint => "blueprint",
            Self::Clay => "clay",
            Self::Anodized => "anodized",
            Self::Paper => "paper",
        }
    }

    /// Canonical kebab-case CLI name matching `clap::ValueEnum`.
    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Technical => "technical",
            Self::F3dMatch => "f3d-match",
            Self::Studio => "studio",
            Self::Gallery => "gallery",
            Self::CadArt => "cad-art",
            Self::Blueprint => "blueprint",
            Self::Clay => "clay",
            Self::Anodized => "anodized",
            Self::Paper => "paper",
        }
    }
}

/// Named multi-view contact sheet layouts expanded into `views` and
/// `render.atlas_columns` before rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum ViewSheet {
    Contact,
    HeroQuad,
    Ortho6,
    Turnaround,
}

impl ViewSheet {
    /// All contact sheets in canonical deterministic order.
    pub const ALL: &'static [Self] = &[
        Self::Contact,
        Self::HeroQuad,
        Self::Ortho6,
        Self::Turnaround,
    ];

    /// Canonical kebab-case CLI name matching `clap::ValueEnum`.
    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::HeroQuad => "hero-quad",
            Self::Ortho6 => "ortho6",
            Self::Turnaround => "turnaround",
        }
    }

    /// Stable snake_case identifier for this contact sheet.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::HeroQuad => "hero_quad",
            Self::Ortho6 => "ortho6",
            Self::Turnaround => "turnaround",
        }
    }

    /// Ordered named views in deterministic atlas tile order.
    pub const fn views(self) -> &'static [NamedView] {
        match self {
            Self::Contact => &[
                NamedView::Front,
                NamedView::Right,
                NamedView::Top,
                NamedView::Iso,
            ],
            Self::HeroQuad => &[
                NamedView::Hero,
                NamedView::HeroLeft,
                NamedView::QuarterTop,
                NamedView::LowAngle,
            ],
            Self::Ortho6 => &[
                NamedView::Front,
                NamedView::Rear,
                NamedView::Left,
                NamedView::Right,
                NamedView::Top,
                NamedView::Bottom,
            ],
            Self::Turnaround => &[
                NamedView::Front,
                NamedView::Right,
                NamedView::Rear,
                NamedView::Left,
            ],
        }
    }

    /// Default atlas column count for this contact sheet.
    pub const fn atlas_columns(self) -> u32 {
        match self {
            Self::Contact | Self::HeroQuad | Self::Turnaround => 2,
            Self::Ortho6 => 3,
        }
    }
}

/// Canonical named multi-view group tokens accepted in `--views`.
pub const VIEW_GROUP_NAMES: &[&str] = &["turnaround", "ortho6", "hero4", "cardinal"];

/// Expands a single `--views` token: either a named multi-view group preset
/// (`turnaround`, `ortho6`, `hero4`, `cardinal`) or a single `NamedView` name.
pub fn expand_view_token(token: &str) -> Result<Vec<NamedView>, String> {
    let trimmed = token.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "turnaround" => Ok(ViewSheet::Turnaround.views().to_vec()),
        "ortho6" => Ok(ViewSheet::Ortho6.views().to_vec()),
        "hero4" => Ok(vec![
            NamedView::Iso,
            NamedView::Front,
            NamedView::Right,
            NamedView::Top,
        ]),
        "cardinal" => Ok(vec![
            NamedView::Front,
            NamedView::Right,
            NamedView::Rear,
            NamedView::Left,
            NamedView::Iso,
        ]),
        _ => trimmed.parse::<NamedView>().map(|view| vec![view]),
    }
}

/// Expands a list of `--views` tokens in deterministic user order, preserving
/// explicit duplicates and rejecting any unknown token.
pub fn expand_view_tokens<S: AsRef<str>>(tokens: &[S]) -> Result<Vec<NamedView>, String> {
    let mut expanded = Vec::new();
    for token in tokens {
        expanded.extend(expand_view_token(token.as_ref())?);
    }
    Ok(expanded)
}

/// Default elevation angle (degrees above the XZ plane) for turntable sweeps.
pub const DEFAULT_TURNTABLE_ELEVATION_DEGREES: f32 = 20.0;

/// Safety upper bound on generated turntable views in a single job.
pub const MAX_TURNTABLE_COUNT: u32 = 360;

/// Deterministic full-orbit turntable sweep around the Y axis, expanded into
/// `views` before camera fitting and rendering.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurntableConfig {
    pub count: u32,
    #[serde(default = "default_turntable_elevation")]
    pub elevation_degrees: f32,
}

impl TurntableConfig {
    /// Validates turntable sweep count and elevation angle.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.count == 0 {
            bail!("turntable count must be at least 1");
        }
        if self.count > MAX_TURNTABLE_COUNT {
            bail!("turntable count exceeds the {MAX_TURNTABLE_COUNT} view safety limit");
        }
        if !self.elevation_degrees.is_finite() || !(-89.0..=89.0).contains(&self.elevation_degrees)
        {
            bail!("turntable elevation must be finite and between -89 and 89 degrees");
        }
        Ok(())
    }

    /// Generates `count` deterministic Y-up `ViewConfig` entries evenly spaced
    /// around 360 degrees starting at azimuth 0 (+Z).
    pub fn expand(&self, camera: CameraKind) -> anyhow::Result<Vec<ViewConfig>> {
        self.validate()?;
        let width = ((self.count.saturating_sub(1)).max(1).ilog10() as usize)
            .saturating_add(1)
            .max(2);
        let step_deg = 360.0 / self.count as f32;
        let mut views = Vec::with_capacity(self.count as usize);
        for index in 0..self.count {
            let direction = orbit_direction(step_deg * index as f32, self.elevation_degrees);
            views.push(ViewConfig {
                id: format!("turntable_{index:0width$}"),
                kind: camera,
                direction,
                up: None,
                fov_degrees: default_fov(),
                padding: default_padding(),
            });
        }
        Ok(views)
    }
}

/// Default azimuth angle (degrees around +Y from +Z) for custom orbit views.
pub const DEFAULT_ORBIT_AZIMUTH_DEGREES: f32 = 0.0;

/// Computes the unit Y-up direction from target toward camera for the given
/// `(azimuth_degrees, elevation_degrees)` pair (azimuth 0° is +Z, +90° is +X).
pub fn orbit_direction(azimuth_degrees: f32, elevation_degrees: f32) -> [f32; 3] {
    let azimuth = azimuth_degrees.to_radians();
    let elevation = elevation_degrees.to_radians();
    let cos_e = elevation.cos();
    [
        cos_e * azimuth.sin(),
        elevation.sin(),
        cos_e * azimuth.cos(),
    ]
}

/// Deterministic single custom orbit camera angle, expanded into a `ViewConfig`
/// named `"orbit"` before camera fitting and rendering.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrbitConfig {
    #[serde(default)]
    pub azimuth_degrees: f32,
    #[serde(default = "default_turntable_elevation")]
    pub elevation_degrees: f32,
}

impl OrbitConfig {
    /// Validates finite azimuth and finite elevation in `-89.0..=89.0`.
    pub fn validate(&self) -> anyhow::Result<()> {
        if !self.azimuth_degrees.is_finite() {
            bail!("orbit azimuth must be finite");
        }
        if !self.elevation_degrees.is_finite() || !(-89.0..=89.0).contains(&self.elevation_degrees)
        {
            bail!("orbit elevation must be finite and between -89 and 89 degrees");
        }
        Ok(())
    }

    /// Expands this orbit angle into a deterministic Y-up `ViewConfig`.
    pub fn expand(&self, camera: CameraKind) -> anyhow::Result<Vec<ViewConfig>> {
        self.validate()?;
        Ok(vec![ViewConfig {
            id: "orbit".to_owned(),
            kind: camera,
            direction: orbit_direction(self.azimuth_degrees, self.elevation_degrees),
            up: None,
            fov_degrees: default_fov(),
            padding: default_padding(),
        }])
    }
}

/// Resolves an optional `ViewSheet` and explicit `views` list into the final
/// `(views, atlas_columns)` pair shared by CLI and YAML configuration paths.
/// Rejects specifying both `sheet` and non-empty `views`.
pub fn resolve_view_sheet(
    sheet: Option<ViewSheet>,
    views: Vec<ViewConfig>,
    atlas_columns: Option<u32>,
    camera: CameraKind,
) -> anyhow::Result<(Vec<ViewConfig>, Option<u32>)> {
    match sheet {
        Some(sheet) => {
            if !views.is_empty() {
                bail!(
                    "cannot specify both sheet '{}' and explicit views",
                    sheet.id()
                );
            }
            let expanded = sheet
                .views()
                .iter()
                .copied()
                .map(|view| ViewConfig::named(view, camera))
                .collect();
            Ok((expanded, atlas_columns.or(Some(sheet.atlas_columns()))))
        }
        None => Ok((views, atlas_columns)),
    }
}

/// Maximum allowed uniform pixel gutter between atlas tiles (`render.atlas_gap` / `--atlas-gap`).
pub const MAX_ATLAS_GAP: u32 = 64;

/// Maximum allowed fractional framing padding (`render.padding` / `--padding`).
pub const MAX_FRAMING_PADDING: f32 = 0.45;

/// Validates fractional framing padding in `0.0..=0.45` and returns the
/// corresponding camera fit-distance multiplier `1.0 / (1.0 - padding)`.
/// `padding == 0.0` returns exact `1.0`.
pub fn framing_padding_scale(padding: f32) -> anyhow::Result<f32> {
    if !padding.is_finite() || !(0.0..=MAX_FRAMING_PADDING).contains(&padding) {
        bail!("framing padding must be finite and between 0.0 and {MAX_FRAMING_PADDING}");
    }
    Ok(1.0 / (1.0 - padding))
}

/// Applies fractional framing padding to all resolved views using the exact
/// `1.0 / (1.0 - padding)` scale factor shared by CLI and YAML paths.
pub fn apply_framing_padding(views: &mut [ViewConfig], padding: f32) -> anyhow::Result<()> {
    let scale = framing_padding_scale(padding)?;
    if padding == 0.0 {
        return Ok(());
    }
    for view in views {
        view.padding *= scale;
    }
    Ok(())
}

/// Resolves optional `sheet`, optional `turntable`, and explicit `views` into
/// the final `(views, atlas_columns)` pair shared by CLI and YAML paths.
/// Rejects combining more than one view source.
pub fn resolve_turntable_or_sheet(
    sheet: Option<ViewSheet>,
    turntable: Option<TurntableConfig>,
    views: Vec<ViewConfig>,
    atlas_columns: Option<u32>,
    camera: CameraKind,
) -> anyhow::Result<(Vec<ViewConfig>, Option<u32>)> {
    match (sheet, turntable) {
        (Some(sheet), Some(_)) => bail!("cannot specify both sheet '{}' and turntable", sheet.id()),
        (None, Some(turntable)) => {
            if !views.is_empty() {
                bail!("cannot specify both turntable and explicit views");
            }
            let expanded = turntable.expand(camera)?;
            Ok((expanded, atlas_columns))
        }
        (sheet, None) => resolve_view_sheet(sheet, views, atlas_columns, camera),
    }
}

/// Resolves optional `sheet`, optional `turntable`, optional `orbit`, and
/// explicit `views` into `(views, atlas_columns)`. Rejects combining more than
/// one view source.
pub fn resolve_view_source(
    sheet: Option<ViewSheet>,
    turntable: Option<TurntableConfig>,
    orbit: Option<OrbitConfig>,
    views: Vec<ViewConfig>,
    atlas_columns: Option<u32>,
    camera: CameraKind,
) -> anyhow::Result<(Vec<ViewConfig>, Option<u32>)> {
    if let Some(orbit) = orbit {
        if let Some(sheet) = sheet {
            bail!("cannot specify both sheet '{}' and orbit", sheet.id());
        }
        if turntable.is_some() {
            bail!("cannot specify both turntable and orbit");
        }
        if !views.is_empty() {
            bail!("cannot specify both orbit and explicit views");
        }
        return Ok((orbit.expand(camera)?, atlas_columns));
    }
    resolve_turntable_or_sheet(sheet, turntable, views, atlas_columns, camera)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamedView {
    Front,
    Rear,
    Left,
    Right,
    Top,
    Bottom,
    Iso,
    Hero,
    HeroLeft,
    LowAngle,
    QuarterTop,
}

impl NamedView {
    /// All named camera views in canonical deterministic order.
    pub const ALL: &'static [Self] = &[
        Self::Front,
        Self::Rear,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
        Self::Iso,
        Self::Hero,
        Self::HeroLeft,
        Self::LowAngle,
        Self::QuarterTop,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Rear => "rear",
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Iso => "iso",
            Self::Hero => "hero",
            Self::HeroLeft => "hero_left",
            Self::LowAngle => "low_angle",
            Self::QuarterTop => "quarter_top",
        }
    }

    /// Direction from the target toward the camera in normalized Y-up space.
    pub fn direction(self) -> [f32; 3] {
        match self {
            Self::Front => [0.0, 0.0, 1.0],
            Self::Rear => [0.0, 0.0, -1.0],
            Self::Left => [-1.0, 0.0, 0.0],
            Self::Right => [1.0, 0.0, 0.0],
            Self::Top => [0.0, 1.0, 0.0],
            Self::Bottom => [0.0, -1.0, 0.0],
            Self::Iso => [1.0, 1.0, 1.0],
            Self::Hero => [0.5677421, 0.3406453, 0.7494196],
            Self::HeroLeft => [-0.5677421, 0.3406453, 0.7494196],
            Self::LowAngle => [0.5629269, 0.1125854, 0.8188027],
            Self::QuarterTop => [0.5277951, 0.6654808, 0.5277951],
        }
    }
}

impl std::str::FromStr for NamedView {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "front" => Ok(Self::Front),
            "rear" | "back" => Ok(Self::Rear),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "iso" | "isometric" => Ok(Self::Iso),
            "hero" => Ok(Self::Hero),
            "hero_left" | "hero-left" => Ok(Self::HeroLeft),
            "low_angle" | "low-angle" => Ok(Self::LowAngle),
            "quarter_top" | "quarter-top" => Ok(Self::QuarterTop),
            _ => Err(format!("unknown view '{value}'")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum UpAxis {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Serialize)]
pub struct NormalizedConfig {
    pub scene: SceneConfig,
    pub render: RenderConfig,
    pub lighting: LightingConfig,
    pub views: Vec<ViewConfig>,
    pub output: OutputConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneConfig {
    pub source: PathBuf,
    #[serde(default = "default_up_axis")]
    pub up_axis: UpAxis,
    #[serde(default)]
    pub units: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderConfig {
    #[serde(default = "default_resolution")]
    pub resolution: [u32; 2],
    #[serde(default = "default_background")]
    pub background: String,
    #[serde(default = "default_base_color")]
    pub base_color: String,
    #[serde(default = "default_material_mode")]
    pub material_mode: MaterialMode,
    #[serde(default)]
    pub antialias: bool,
    /// When set, pack all views into one GPU-rendered PNG atlas using this
    /// many tile columns. Resolution remains the per-view tile size.
    #[serde(default)]
    pub atlas_columns: Option<u32>,
    /// Uniform pixel gutter between adjacent atlas tiles (`0..=64`, default `0`).
    #[serde(default)]
    pub atlas_gap: u32,
    /// Extra fractional framing margin around the fitted subject (`0.0..=0.45`).
    /// Scales camera fit distance by `1.0 / (1.0 - padding)`; `0.0` is identity.
    #[serde(default)]
    pub padding: f32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            resolution: default_resolution(),
            background: default_background(),
            base_color: default_base_color(),
            material_mode: default_material_mode(),
            antialias: false,
            atlas_columns: None,
            atlas_gap: 0,
            padding: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightingConfig {
    #[serde(default = "default_lighting_preset")]
    pub preset: LightingPreset,
    #[serde(default = "default_ambient")]
    pub ambient: f32,
    #[serde(default = "default_light_direction")]
    pub direction: [f32; 3],
    #[serde(default = "default_light_intensity")]
    pub intensity: f32,
    #[serde(default = "default_light_color")]
    pub color: String,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            preset: default_lighting_preset(),
            ambient: default_ambient(),
            direction: default_light_direction(),
            intensity: default_light_intensity(),
            color: default_light_color(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewConfig {
    pub id: String,
    #[serde(default = "default_camera_kind", rename = "type")]
    pub kind: CameraKind,
    pub direction: [f32; 3],
    #[serde(default)]
    pub up: Option<[f32; 3]>,
    #[serde(default = "default_fov")]
    pub fov_degrees: f32,
    #[serde(default = "default_padding")]
    pub padding: f32,
}

impl ViewConfig {
    pub fn named(view: NamedView, kind: CameraKind) -> Self {
        Self {
            id: view.id().to_owned(),
            kind,
            direction: view.direction(),
            up: None,
            fov_degrees: default_fov(),
            padding: default_padding(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputConfig {
    #[serde(default = "default_output_directory")]
    pub directory: PathBuf,
    #[serde(default = "default_naming")]
    pub naming: String,
    #[serde(default)]
    pub single_file: Option<PathBuf>,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            directory: default_output_directory(),
            naming: default_naming(),
            single_file: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JobFile {
    version: u32,
    scene: SceneConfig,
    #[serde(default)]
    render: RenderConfig,
    #[serde(default)]
    lighting: LightingConfig,
    #[serde(default)]
    sheet: Option<ViewSheet>,
    #[serde(default)]
    turntable: Option<TurntableConfig>,
    #[serde(default)]
    orbit: Option<OrbitConfig>,
    #[serde(default)]
    views: Vec<ViewConfig>,
    #[serde(default)]
    output: OutputConfig,
}

impl JobFile {
    fn into_normalized(mut self, base: &Path) -> anyhow::Result<NormalizedConfig> {
        if self.version != CONFIG_VERSION {
            bail!(
                "unsupported configuration version {}; expected {}",
                self.version,
                CONFIG_VERSION
            );
        }
        if self.scene.source.is_relative() {
            self.scene.source = base.join(&self.scene.source);
        }
        let (mut views, atlas_columns) = resolve_view_source(
            self.sheet,
            self.turntable,
            self.orbit,
            self.views,
            self.render.atlas_columns,
            default_camera_kind(),
        )?;
        apply_framing_padding(&mut views, self.render.padding)?;
        self.render.atlas_columns = atlas_columns;
        let config = NormalizedConfig {
            scene: self.scene,
            render: self.render,
            lighting: self.lighting,
            views,
            output: self.output,
        };
        config.validate()?;
        Ok(config)
    }
}

impl NormalizedConfig {
    /// Parses, normalizes, and validates a YAML job configuration from raw bytes
    /// relative to `base` without touching the filesystem or GPU.
    pub fn from_yaml_bytes(bytes: &[u8], base: &Path) -> anyhow::Result<Self> {
        let job: JobFile = serde_yaml::from_slice(bytes).context("invalid YAML configuration")?;
        job.into_normalized(base)
    }

    pub fn from_yaml(path: &Path) -> anyhow::Result<Self> {
        let bytes = fs::read(path)
            .with_context(|| format!("failed to read configuration '{}'", path.display()))?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        Self::from_yaml_bytes(&bytes, base)
            .with_context(|| format!("invalid YAML configuration '{}'", path.display()))
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if self.views.is_empty() {
            bail!("at least one view is required");
        }
        if self.render.resolution[0] == 0 || self.render.resolution[1] == 0 {
            bail!("render resolution must be non-zero");
        }
        if self.render.resolution[0] > 16_384 || self.render.resolution[1] > 16_384 {
            bail!("render resolution exceeds the 16384 pixel safety limit");
        }
        if self.render.atlas_columns == Some(0) {
            bail!("atlas column count must be positive");
        }
        if self.render.atlas_gap > MAX_ATLAS_GAP {
            bail!("atlas gap must be between 0 and {MAX_ATLAS_GAP} pixels");
        }
        framing_padding_scale(self.render.padding)?;
        if self
            .views
            .iter()
            .any(|view| !(1.0..179.0).contains(&view.fov_degrees))
        {
            bail!("camera field of view must be between 1 and 179 degrees");
        }
        if self.views.iter().any(|view| view.padding <= 0.0) {
            bail!("camera padding must be positive");
        }
        if !self.lighting.ambient.is_finite() || self.lighting.ambient < 0.0 {
            bail!("lighting ambient must be finite and non-negative");
        }
        if !self.lighting.intensity.is_finite() || self.lighting.intensity < 0.0 {
            bail!("lighting intensity must be finite and non-negative");
        }
        parse_background_color(&self.render.background)?;
        parse_hex_color(&self.render.base_color)?;
        parse_hex_color(&self.lighting.color)?;
        Ok(())
    }
}

pub fn parse_resolution(value: &str) -> Result<[u32; 2], String> {
    let (width, height) = value
        .split_once(['x', 'X'])
        .ok_or_else(|| "resolution must look like WIDTHxHEIGHT".to_owned())?;
    let width = width
        .parse::<u32>()
        .map_err(|_| "invalid resolution width".to_owned())?;
    let height = height
        .parse::<u32>()
        .map_err(|_| "invalid resolution height".to_owned())?;
    if width == 0 || height == 0 {
        return Err("resolution must be non-zero".to_owned());
    }
    Ok([width, height])
}

pub fn parse_vec3(value: &str) -> Result<[f32; 3], String> {
    let components = value
        .split(',')
        .map(str::trim)
        .map(|item| item.parse::<f32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "vector must contain three comma-separated numbers".to_owned())?;
    components
        .try_into()
        .map_err(|_| "vector must contain exactly three components".to_owned())
}

pub fn parse_hex_color(value: &str) -> anyhow::Result<[f32; 4]> {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 {
        bail!("color must use #RRGGBB format");
    }
    let channel = |range| -> anyhow::Result<f32> {
        let byte = u8::from_str_radix(&value[range], 16).context("invalid hexadecimal color")?;
        Ok(srgb_to_linear(f32::from(byte) / 255.0))
    };
    Ok([channel(0..2)?, channel(2..4)?, channel(4..6)?, 1.0])
}

/// Canonical named art background palettes (`(id, #RRGGBB)`).
pub const BACKGROUND_PALETTES: &[(&str, &str)] = &[
    ("studio", "#1f2329"),
    ("slate", "#334155"),
    ("paper", "#f7f5f0"),
    ("blueprint", "#0c2340"),
    ("charcoal", "#252525"),
];

/// Standard named background keywords accepted alongside `BACKGROUND_PALETTES`.
pub const NAMED_BACKGROUNDS: &[&str] = &["transparent", "white", "black"];

/// Resolves a named art background palette to its canonical `#RRGGBB` hex string.
pub fn resolve_background_palette(name: &str) -> Option<&'static str> {
    let key = name.trim().to_ascii_lowercase();
    BACKGROUND_PALETTES
        .iter()
        .find(|(id, _)| *id == key)
        .map(|(_, hex)| *hex)
}

/// Serializable catalog entry for a lighting preset.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LightingPresetSpec {
    pub id: &'static str,
    pub cli_name: &'static str,
    pub default_background: &'static str,
    pub default_ambient: f32,
    pub default_intensity: f32,
    pub default_material_mode: MaterialMode,
}

/// Serializable catalog entry for a named camera view.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NamedViewSpec {
    pub id: &'static str,
    pub direction: [f32; 3],
}

/// Serializable catalog entry for a multi-view contact sheet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ViewSheetSpec {
    pub id: &'static str,
    pub cli_name: &'static str,
    pub views: Vec<&'static str>,
    pub atlas_columns: u32,
}

/// Serializable catalog entry for a named multi-view group token in `--views`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ViewGroupSpec {
    pub id: &'static str,
    pub views: Vec<&'static str>,
}

/// Serializable catalog entry for a named background palette.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackgroundPaletteSpec {
    pub id: &'static str,
    pub hex: &'static str,
}

/// Deterministic machine-readable catalog of all built-in renderer presets,
/// named views, contact sheets, and background palettes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PresetCatalog {
    pub lighting_presets: Vec<LightingPresetSpec>,
    pub views: Vec<NamedViewSpec>,
    pub view_groups: Vec<ViewGroupSpec>,
    pub sheets: Vec<ViewSheetSpec>,
    pub background_palettes: Vec<BackgroundPaletteSpec>,
    pub named_backgrounds: Vec<&'static str>,
    pub turntable_default_elevation_degrees: f32,
    pub turntable_max_count: u32,
    pub max_framing_padding: f32,
}

/// Builds the canonical deterministic `PresetCatalog` directly from the
/// single-owner enum/constant definitions (no GPU initialization required).
pub fn preset_catalog() -> PresetCatalog {
    PresetCatalog {
        lighting_presets: LightingPreset::ALL
            .iter()
            .copied()
            .map(|preset| LightingPresetSpec {
                id: preset.id(),
                cli_name: preset.cli_name(),
                default_background: preset.default_background(),
                default_ambient: preset.default_ambient(),
                default_intensity: preset.default_intensity(),
                default_material_mode: preset.default_material_mode(),
            })
            .collect(),
        views: NamedView::ALL
            .iter()
            .copied()
            .map(|view| NamedViewSpec {
                id: view.id(),
                direction: view.direction(),
            })
            .collect(),
        view_groups: VIEW_GROUP_NAMES
            .iter()
            .copied()
            .filter_map(|id| {
                expand_view_token(id).ok().map(|views| ViewGroupSpec {
                    id,
                    views: views.into_iter().map(NamedView::id).collect(),
                })
            })
            .collect(),
        sheets: ViewSheet::ALL
            .iter()
            .copied()
            .map(|sheet| ViewSheetSpec {
                id: sheet.id(),
                cli_name: sheet.cli_name(),
                views: sheet.views().iter().map(|view| view.id()).collect(),
                atlas_columns: sheet.atlas_columns(),
            })
            .collect(),
        background_palettes: BACKGROUND_PALETTES
            .iter()
            .map(|&(id, hex)| BackgroundPaletteSpec { id, hex })
            .collect(),
        named_backgrounds: NAMED_BACKGROUNDS.to_vec(),
        turntable_default_elevation_degrees: DEFAULT_TURNTABLE_ELEVATION_DEGREES,
        turntable_max_count: MAX_TURNTABLE_COUNT,
        max_framing_padding: MAX_FRAMING_PADDING,
    }
}

/// Serializable schema metadata for a single YAML configuration field.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigFieldSchema {
    pub name: &'static str,
    pub field_type: &'static str,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<&'static str>,
}

/// Serializable schema metadata for a top-level YAML configuration section.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigSectionSchema {
    pub name: &'static str,
    pub deny_unknown_fields: bool,
    pub fields: Vec<ConfigFieldSchema>,
}

/// Serializable numeric bounds referenced by `NormalizedConfig::validate()` and
/// view-source validators.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigBoundsSchema {
    pub config_version: u32,
    pub max_resolution: u32,
    pub max_atlas_gap: u32,
    pub min_framing_padding: f32,
    pub max_framing_padding: f32,
    pub max_turntable_count: u32,
    pub turntable_default_elevation_degrees: f32,
    pub orbit_default_azimuth_degrees: f32,
    pub min_elevation_degrees: f32,
    pub max_elevation_degrees: f32,
    pub min_fov_degrees_exclusive: f32,
    pub max_fov_degrees_exclusive: f32,
}

/// Serializable valid enum/token values for YAML job configurations.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigEnumsSchema {
    pub lighting_presets: Vec<&'static str>,
    pub views: Vec<&'static str>,
    pub view_groups: Vec<&'static str>,
    pub sheets: Vec<&'static str>,
    pub background_palettes: Vec<&'static str>,
    pub named_backgrounds: Vec<&'static str>,
    pub camera_kinds: Vec<&'static str>,
    pub material_modes: Vec<&'static str>,
    pub up_axes: Vec<&'static str>,
}

/// Deterministic machine-readable schema for `look` YAML configuration files.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigSchema {
    pub config_version: u32,
    pub deny_unknown_fields: bool,
    pub bounds: ConfigBoundsSchema,
    pub enums: ConfigEnumsSchema,
    pub sections: Vec<ConfigSectionSchema>,
}

/// Builds the canonical deterministic `ConfigSchema` directly from the
/// single-owner constants and enums in `config.rs` (zero GPU initialization).
pub fn config_schema() -> ConfigSchema {
    ConfigSchema {
        config_version: CONFIG_VERSION,
        deny_unknown_fields: true,
        bounds: ConfigBoundsSchema {
            config_version: CONFIG_VERSION,
            max_resolution: 16_384,
            max_atlas_gap: MAX_ATLAS_GAP,
            min_framing_padding: 0.0,
            max_framing_padding: MAX_FRAMING_PADDING,
            max_turntable_count: MAX_TURNTABLE_COUNT,
            turntable_default_elevation_degrees: DEFAULT_TURNTABLE_ELEVATION_DEGREES,
            orbit_default_azimuth_degrees: DEFAULT_ORBIT_AZIMUTH_DEGREES,
            min_elevation_degrees: -89.0,
            max_elevation_degrees: 89.0,
            min_fov_degrees_exclusive: 1.0,
            max_fov_degrees_exclusive: 179.0,
        },
        enums: ConfigEnumsSchema {
            lighting_presets: LightingPreset::ALL.iter().map(|p| p.id()).collect(),
            views: NamedView::ALL.iter().map(|v| v.id()).collect(),
            view_groups: VIEW_GROUP_NAMES.to_vec(),
            sheets: ViewSheet::ALL.iter().map(|s| s.id()).collect(),
            background_palettes: BACKGROUND_PALETTES.iter().map(|(id, _)| *id).collect(),
            named_backgrounds: NAMED_BACKGROUNDS.to_vec(),
            camera_kinds: vec!["perspective", "orthographic"],
            material_modes: vec!["technical", "source"],
            up_axes: vec!["x", "y", "z"],
        },
        sections: vec![
            ConfigSectionSchema {
                name: "scene",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "source",
                        field_type: "path",
                        required: true,
                        default: None,
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "up_axis",
                        field_type: "enum",
                        required: false,
                        default: Some("y"),
                        bounds: Some("x|y|z"),
                    },
                    ConfigFieldSchema {
                        name: "units",
                        field_type: "string?",
                        required: false,
                        default: None,
                        bounds: None,
                    },
                ],
            },
            ConfigSectionSchema {
                name: "render",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "resolution",
                        field_type: "[u32; 2]",
                        required: false,
                        default: Some("[1024, 1024]"),
                        bounds: Some("1..=16384 per axis"),
                    },
                    ConfigFieldSchema {
                        name: "background",
                        field_type: "string",
                        required: false,
                        default: Some("#252525"),
                        bounds: Some("palette|named|#RRGGBB|#RRGGBBAA"),
                    },
                    ConfigFieldSchema {
                        name: "base_color",
                        field_type: "string",
                        required: false,
                        default: Some("#b8c0c8"),
                        bounds: Some("#RRGGBB"),
                    },
                    ConfigFieldSchema {
                        name: "material_mode",
                        field_type: "enum",
                        required: false,
                        default: Some("technical"),
                        bounds: Some("technical|source"),
                    },
                    ConfigFieldSchema {
                        name: "antialias",
                        field_type: "bool",
                        required: false,
                        default: Some("false"),
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "atlas_columns",
                        field_type: "u32?",
                        required: false,
                        default: None,
                        bounds: Some(">= 1"),
                    },
                    ConfigFieldSchema {
                        name: "atlas_gap",
                        field_type: "u32",
                        required: false,
                        default: Some("0"),
                        bounds: Some("0..=64"),
                    },
                    ConfigFieldSchema {
                        name: "padding",
                        field_type: "f32",
                        required: false,
                        default: Some("0.0"),
                        bounds: Some("0.0..=0.45"),
                    },
                ],
            },
            ConfigSectionSchema {
                name: "lighting",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "preset",
                        field_type: "enum",
                        required: false,
                        default: Some("technical"),
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "ambient",
                        field_type: "f32",
                        required: false,
                        default: Some("0.35"),
                        bounds: Some(">= 0.0, finite"),
                    },
                    ConfigFieldSchema {
                        name: "direction",
                        field_type: "[f32; 3]",
                        required: false,
                        default: Some("[-1.0, -2.0, -3.0]"),
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "intensity",
                        field_type: "f32",
                        required: false,
                        default: Some("0.85"),
                        bounds: Some(">= 0.0, finite"),
                    },
                    ConfigFieldSchema {
                        name: "color",
                        field_type: "string",
                        required: false,
                        default: Some("#ffffff"),
                        bounds: Some("#RRGGBB"),
                    },
                ],
            },
            ConfigSectionSchema {
                name: "sheet",
                deny_unknown_fields: true,
                fields: vec![ConfigFieldSchema {
                    name: "sheet",
                    field_type: "enum?",
                    required: false,
                    default: None,
                    bounds: Some("mutually exclusive with views/turntable/orbit"),
                }],
            },
            ConfigSectionSchema {
                name: "turntable",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "count",
                        field_type: "u32",
                        required: true,
                        default: None,
                        bounds: Some("1..=360"),
                    },
                    ConfigFieldSchema {
                        name: "elevation_degrees",
                        field_type: "f32",
                        required: false,
                        default: Some("20.0"),
                        bounds: Some("-89.0..=89.0, finite"),
                    },
                ],
            },
            ConfigSectionSchema {
                name: "orbit",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "azimuth_degrees",
                        field_type: "f32",
                        required: false,
                        default: Some("0.0"),
                        bounds: Some("finite"),
                    },
                    ConfigFieldSchema {
                        name: "elevation_degrees",
                        field_type: "f32",
                        required: false,
                        default: Some("20.0"),
                        bounds: Some("-89.0..=89.0, finite"),
                    },
                ],
            },
            ConfigSectionSchema {
                name: "views",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "id",
                        field_type: "string",
                        required: true,
                        default: None,
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "type",
                        field_type: "enum",
                        required: false,
                        default: Some("perspective"),
                        bounds: Some("perspective|orthographic"),
                    },
                    ConfigFieldSchema {
                        name: "direction",
                        field_type: "[f32; 3]",
                        required: true,
                        default: None,
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "up",
                        field_type: "[f32; 3]?",
                        required: false,
                        default: None,
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "fov_degrees",
                        field_type: "f32",
                        required: false,
                        default: Some("35.0"),
                        bounds: Some("1.0 < fov < 179.0"),
                    },
                    ConfigFieldSchema {
                        name: "padding",
                        field_type: "f32",
                        required: false,
                        default: Some("1.1"),
                        bounds: Some("> 0.0"),
                    },
                ],
            },
            ConfigSectionSchema {
                name: "output",
                deny_unknown_fields: true,
                fields: vec![
                    ConfigFieldSchema {
                        name: "directory",
                        field_type: "path",
                        required: false,
                        default: Some("renders"),
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "naming",
                        field_type: "string",
                        required: false,
                        default: Some("{view}.png"),
                        bounds: None,
                    },
                    ConfigFieldSchema {
                        name: "single_file",
                        field_type: "path?",
                        required: false,
                        default: None,
                        bounds: None,
                    },
                ],
            },
        ],
    }
}

/// Parses a background color string accepted by `--background` and YAML
/// `render.background`: named art palettes (`studio`, `slate`, `paper`,
/// `blueprint`, `charcoal`), standard names (`transparent`, `white`, `black`),
/// `#RRGGBB`, or `#RRGGBBAA`. RGB channels are returned in linear space; alpha
/// is linear in `0.0..=1.0`.
pub fn parse_background_color(value: &str) -> anyhow::Result<[f32; 4]> {
    let trimmed = value.trim();
    if let Some(hex) = resolve_background_palette(trimmed) {
        return parse_hex_color(hex);
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "transparent" => return Ok([0.0, 0.0, 0.0, 0.0]),
        "white" => return parse_hex_color("#ffffff"),
        "black" => return parse_hex_color("#000000"),
        _ => {}
    }
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 8 {
        let srgb_channel = |range| -> anyhow::Result<f32> {
            let byte = u8::from_str_radix(&hex[range], 16).context("invalid hexadecimal color")?;
            Ok(srgb_to_linear(f32::from(byte) / 255.0))
        };
        let alpha = u8::from_str_radix(&hex[6..8], 16).context("invalid hexadecimal color")?;
        return Ok([
            srgb_channel(0..2)?,
            srgb_channel(2..4)?,
            srgb_channel(4..6)?,
            f32::from(alpha) / 255.0,
        ]);
    }
    if hex.len() == 6 {
        return parse_hex_color(trimmed);
    }
    bail!(
        "invalid background '{trimmed}'; expected a palette (studio, slate, paper, blueprint, charcoal), named color (transparent, white, black), #RRGGBB, or #RRGGBBAA"
    );
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn default_up_axis() -> UpAxis {
    UpAxis::Y
}
fn default_resolution() -> [u32; 2] {
    [1024, 1024]
}
fn default_background() -> String {
    "#252525".to_owned()
}
fn default_base_color() -> String {
    "#b8c0c8".to_owned()
}
fn default_material_mode() -> MaterialMode {
    MaterialMode::Technical
}
fn default_ambient() -> f32 {
    0.35
}
fn default_lighting_preset() -> LightingPreset {
    LightingPreset::Technical
}
fn default_light_direction() -> [f32; 3] {
    [-1.0, -2.0, -3.0]
}
fn default_light_intensity() -> f32 {
    0.85
}
fn default_light_color() -> String {
    "#ffffff".to_owned()
}
fn default_camera_kind() -> CameraKind {
    CameraKind::Perspective
}
fn default_fov() -> f32 {
    35.0
}
fn default_padding() -> f32 {
    1.1
}
fn default_turntable_elevation() -> f32 {
    DEFAULT_TURNTABLE_ELEVATION_DEGREES
}
fn default_output_directory() -> PathBuf {
    PathBuf::from("renders")
}
fn default_naming() -> String {
    "{view}.png".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resolution() {
        assert_eq!(parse_resolution("640x480").unwrap(), [640, 480]);
        assert!(parse_resolution("640").is_err());
    }

    #[test]
    fn named_views_have_stable_ids() {
        assert_eq!(NamedView::Iso.id(), "iso");
        assert_eq!("back".parse::<NamedView>().unwrap(), NamedView::Rear);
    }

    #[test]
    fn color_is_converted_to_linear() {
        let white = parse_hex_color("#ffffff").unwrap();
        let black = parse_hex_color("#000000").unwrap();
        assert_eq!(white, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(black, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn lighting_preset_yaml_round_trip() {
        let cases = [
            ("technical", LightingPreset::Technical),
            ("f3d_match", LightingPreset::F3dMatch),
            ("studio", LightingPreset::Studio),
            ("gallery", LightingPreset::Gallery),
            ("cad_art", LightingPreset::CadArt),
            ("blueprint", LightingPreset::Blueprint),
            ("clay", LightingPreset::Clay),
            ("anodized", LightingPreset::Anodized),
            ("paper", LightingPreset::Paper),
        ];
        for (name, expected) in cases {
            let yaml = format!(
                "version: 1\nscene:\n  source: part.glb\nlighting:\n  preset: {name}\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n"
            );
            let job: JobFile = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(job.lighting.preset, expected);
            let config = NormalizedConfig {
                scene: job.scene,
                render: job.render,
                lighting: job.lighting,
                views: job.views,
                output: job.output,
            };
            config.validate().unwrap();
            let serialized = serde_yaml::to_string(&config.lighting.preset).unwrap();
            assert_eq!(serialized.trim(), name);
        }
    }

    #[test]
    fn unknown_yaml_field_is_rejected() {
        let yaml = "version: 1\nscene:\n  source: part.glb\nlighting:\n  preset: studio\n  exposure: 1.5\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(serde_yaml::from_str::<JobFile>(yaml).is_err());

        let top_level = "version: 1\nscene:\n  source: part.glb\nunknown_section: true\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(serde_yaml::from_str::<JobFile>(top_level).is_err());
    }

    #[test]
    fn lighting_validation_rejects_negative_or_non_finite() {
        let base = |lighting: LightingConfig| NormalizedConfig {
            scene: SceneConfig {
                source: PathBuf::from("part.glb"),
                up_axis: UpAxis::Y,
                units: None,
            },
            render: RenderConfig::default(),
            lighting,
            views: vec![ViewConfig::named(NamedView::Iso, CameraKind::Perspective)],
            output: OutputConfig::default(),
        };
        let neg_ambient = LightingConfig {
            ambient: -0.01,
            ..LightingConfig::default()
        };
        assert!(base(neg_ambient).validate().is_err());
        let nan_intensity = LightingConfig {
            intensity: f32::NAN,
            ..LightingConfig::default()
        };
        assert!(base(nan_intensity).validate().is_err());
    }

    #[test]
    fn lighting_preset_defaults_are_valid() {
        for preset in [
            LightingPreset::Technical,
            LightingPreset::F3dMatch,
            LightingPreset::Studio,
            LightingPreset::Gallery,
            LightingPreset::CadArt,
            LightingPreset::Blueprint,
            LightingPreset::Clay,
            LightingPreset::Anodized,
            LightingPreset::Paper,
        ] {
            assert!(parse_hex_color(preset.default_background()).is_ok());
            assert!(preset.default_ambient().is_finite() && preset.default_ambient() >= 0.0);
            assert!(preset.default_intensity().is_finite() && preset.default_intensity() >= 0.0);
        }
        assert_eq!(LightingPreset::Blueprint.default_background(), "#0c2340");
        assert_eq!(LightingPreset::Clay.default_background(), "#dcd8d0");
        assert_eq!(LightingPreset::Anodized.default_background(), "#12161c");
        assert_eq!(LightingPreset::Anodized.default_ambient(), 0.06);
        assert_eq!(LightingPreset::Paper.default_background(), "#f7f5f0");
        assert_eq!(LightingPreset::Paper.default_ambient(), 0.14);
    }

    #[test]
    fn view_sheet_yaml_round_trip_and_expansion() {
        let cases = [
            (
                "contact",
                ViewSheet::Contact,
                &["front", "right", "top", "iso"][..],
                2,
            ),
            (
                "hero_quad",
                ViewSheet::HeroQuad,
                &["hero", "hero_left", "quarter_top", "low_angle"][..],
                2,
            ),
            (
                "ortho6",
                ViewSheet::Ortho6,
                &["front", "rear", "left", "right", "top", "bottom"][..],
                3,
            ),
            (
                "turnaround",
                ViewSheet::Turnaround,
                &["front", "right", "rear", "left"][..],
                2,
            ),
        ];
        for (name, expected, view_ids, cols) in cases {
            let yaml = format!("version: 1\nscene:\n  source: part.glb\nsheet: {name}\n");
            let job: JobFile = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(job.sheet, Some(expected));
            let serialized = serde_yaml::to_string(&expected).unwrap();
            assert_eq!(serialized.trim(), name);
            let config = job.into_normalized(Path::new(".")).unwrap();
            let got_ids: Vec<&str> = config.views.iter().map(|v| v.id.as_str()).collect();
            assert_eq!(got_ids, view_ids);
            assert_eq!(config.render.atlas_columns, Some(cols));
        }

        let override_yaml =
            "version: 1\nscene:\n  source: part.glb\nsheet: contact\nrender:\n  atlas_columns: 4\n";
        let job: JobFile = serde_yaml::from_str(override_yaml).unwrap();
        let config = job.into_normalized(Path::new(".")).unwrap();
        assert_eq!(config.render.atlas_columns, Some(4));
    }

    #[test]
    fn view_sheet_conflicts_with_explicit_views_and_empty_fails() {
        let conflict = "version: 1\nscene:\n  source: part.glb\nsheet: contact\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        let job: JobFile = serde_yaml::from_str(conflict).unwrap();
        assert!(job.into_normalized(Path::new(".")).is_err());

        let neither = "version: 1\nscene:\n  source: part.glb\n";
        let job: JobFile = serde_yaml::from_str(neither).unwrap();
        assert!(job.into_normalized(Path::new(".")).is_err());
    }

    #[test]
    fn hero_views_parse_and_have_normalized_directions() {
        let cases = [
            ("hero", "hero", NamedView::Hero),
            ("hero_left", "hero-left", NamedView::HeroLeft),
            ("low_angle", "low-angle", NamedView::LowAngle),
            ("quarter_top", "quarter-top", NamedView::QuarterTop),
        ];
        for (snake, kebab, expected) in cases {
            assert_eq!(expected.id(), snake);
            assert_eq!(snake.parse::<NamedView>().unwrap(), expected);
            assert_eq!(kebab.parse::<NamedView>().unwrap(), expected);
            let dir = expected.direction();
            let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
            assert!((len - 1.0).abs() < 1.0e-6);
        }
    }

    #[test]
    fn parse_helpers_handle_edge_cases() {
        assert_eq!(parse_resolution("320X240").unwrap(), [320, 240]);
        assert!(parse_resolution("0x240").is_err());
        assert!(parse_resolution("320x0").is_err());

        assert_eq!(parse_vec3(" -1, 2.5 , -3 ").unwrap(), [-1.0, 2.5, -3.0]);
        assert!(parse_vec3("1,2").is_err());
        assert!(parse_vec3("1,2,3,4").is_err());
        assert!(parse_vec3("1,bad,3").is_err());

        assert!(parse_hex_color("abcdef").is_ok());
        assert!(parse_hex_color("#fff").is_err());
        assert!(parse_hex_color("#zzzzzz").is_err());

        assert_eq!("isometric".parse::<NamedView>().unwrap(), NamedView::Iso);
        assert_eq!("rear".parse::<NamedView>().unwrap(), NamedView::Rear);
        assert!("diagonal".parse::<NamedView>().is_err());
    }

    #[test]
    fn validate_rejects_invalid_render_and_view_settings() {
        let valid = || NormalizedConfig {
            scene: SceneConfig {
                source: PathBuf::from("part.glb"),
                up_axis: UpAxis::Y,
                units: None,
            },
            render: RenderConfig::default(),
            lighting: LightingConfig::default(),
            views: vec![ViewConfig::named(NamedView::Iso, CameraKind::Perspective)],
            output: OutputConfig::default(),
        };

        let mut cfg = valid();
        cfg.views.clear();
        assert!(cfg.validate().is_err());

        let mut cfg = valid();
        cfg.render.resolution = [0, 512];
        assert!(cfg.validate().is_err());

        let mut cfg = valid();
        cfg.render.resolution = [16_385, 512];
        assert!(cfg.validate().is_err());

        let mut cfg = valid();
        cfg.render.atlas_columns = Some(0);
        assert!(cfg.validate().is_err());

        let mut cfg = valid();
        cfg.views[0].fov_degrees = 180.0;
        assert!(cfg.validate().is_err());

        let mut cfg = valid();
        cfg.views[0].padding = 0.0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn turntable_angles_are_deterministic_and_normalized() {
        let cfg = TurntableConfig {
            count: 4,
            elevation_degrees: 0.0,
        };
        let first = cfg.expand(CameraKind::Perspective).unwrap();
        let second = cfg.expand(CameraKind::Perspective).unwrap();
        assert_eq!(first.len(), 4);
        let ids: Vec<&str> = first.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "turntable_00",
                "turntable_01",
                "turntable_02",
                "turntable_03"
            ]
        );
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.direction, b.direction);
            let len = (a.direction[0] * a.direction[0]
                + a.direction[1] * a.direction[1]
                + a.direction[2] * a.direction[2])
                .sqrt();
            assert!((len - 1.0).abs() < 1.0e-6);
        }
        // Starts at +Z (front), then +X (right), -Z (rear), -X (left).
        assert!((first[0].direction[2] - 1.0).abs() < 1.0e-6);
        assert!((first[1].direction[0] - 1.0).abs() < 1.0e-6);
        assert!((first[2].direction[2] + 1.0).abs() < 1.0e-6);
        assert!((first[3].direction[0] + 1.0).abs() < 1.0e-6);
    }

    #[test]
    fn turntable_validation_rejects_bad_count_and_elevation() {
        let bad_cases = [
            TurntableConfig {
                count: 0,
                elevation_degrees: 20.0,
            },
            TurntableConfig {
                count: MAX_TURNTABLE_COUNT + 1,
                elevation_degrees: 20.0,
            },
            TurntableConfig {
                count: 8,
                elevation_degrees: -90.0,
            },
            TurntableConfig {
                count: 8,
                elevation_degrees: 90.0,
            },
            TurntableConfig {
                count: 8,
                elevation_degrees: f32::NAN,
            },
            TurntableConfig {
                count: 8,
                elevation_degrees: f32::INFINITY,
            },
        ];
        for cfg in bad_cases {
            assert!(cfg.validate().is_err());
            assert!(cfg.expand(CameraKind::Perspective).is_err());
        }
    }

    #[test]
    fn turntable_yaml_round_trip_unknown_field_and_conflicts() {
        let yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  atlas_columns: 4\nturntable:\n  count: 8\n  elevation_degrees: 15.0\n";
        let job: JobFile = serde_yaml::from_str(yaml).unwrap();
        let serialized = serde_yaml::to_string(&job.turntable.unwrap()).unwrap();
        let round_tripped: TurntableConfig = serde_yaml::from_str(&serialized).unwrap();
        assert_eq!(round_tripped, job.turntable.unwrap());
        let config = job.into_normalized(Path::new(".")).unwrap();
        assert_eq!(config.views.len(), 8);
        assert_eq!(config.render.atlas_columns, Some(4));
        let ids: Vec<&str> = config.views.iter().map(|v| v.id.as_str()).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);

        // Unknown field inside turntable must fail validation.
        let unknown =
            "version: 1\nscene:\n  source: part.glb\nturntable:\n  count: 4\n  speed: 2.0\n";
        assert!(serde_yaml::from_str::<JobFile>(unknown).is_err());

        // Conflicts with sheet and explicit views must fail.
        let vs_sheet =
            "version: 1\nscene:\n  source: part.glb\nsheet: contact\nturntable:\n  count: 4\n";
        assert!(
            serde_yaml::from_str::<JobFile>(vs_sheet)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
        let vs_views = "version: 1\nscene:\n  source: part.glb\nturntable:\n  count: 4\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(
            serde_yaml::from_str::<JobFile>(vs_views)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );

        // Padding scales deterministically to 3 digits for > 100 views.
        let wide = TurntableConfig {
            count: 101,
            elevation_degrees: 10.0,
        }
        .expand(CameraKind::Orthographic)
        .unwrap();
        assert_eq!(wide[0].id, "turntable_000");
        assert_eq!(wide[100].id, "turntable_100");
    }

    #[test]
    fn background_palettes_parse_case_insensitively_and_deterministically() {
        let cases = [
            ("studio", "STUDIO", "#1f2329"),
            ("slate", "Slate", "#334155"),
            ("paper", "PAPER", "#f7f5f0"),
            ("blueprint", "BluePrint", "#0c2340"),
            ("charcoal", "  Charcoal  ", "#252525"),
        ];
        for (lower, mixed, hex) in cases {
            assert_eq!(resolve_background_palette(lower), Some(hex));
            assert_eq!(resolve_background_palette(mixed), Some(hex));
            let expected = parse_hex_color(hex).unwrap();
            let got_lower = parse_background_color(lower).unwrap();
            let got_mixed = parse_background_color(mixed).unwrap();
            assert_eq!(got_lower, expected);
            assert_eq!(got_mixed, expected);
            assert_eq!(got_lower[3], 1.0);
        }
        assert_eq!(
            parse_background_color("TRANSPARENT").unwrap(),
            [0.0, 0.0, 0.0, 0.0]
        );
        assert_eq!(
            parse_background_color("white").unwrap(),
            [1.0, 1.0, 1.0, 1.0]
        );
        assert_eq!(
            parse_background_color("Black").unwrap(),
            [0.0, 0.0, 0.0, 1.0]
        );
        let rgba = parse_background_color("#ff000080").unwrap();
        assert!((rgba[0] - 1.0).abs() < 1.0e-6);
        assert_eq!(rgba[1], 0.0);
        assert_eq!(rgba[2], 0.0);
        assert!((rgba[3] - (128.0 / 255.0)).abs() < 1.0e-6);
        assert_eq!(
            parse_background_color("#112233").unwrap(),
            parse_hex_color("#112233").unwrap()
        );
    }

    #[test]
    fn background_palette_yaml_round_trip_and_invalid_rejected() {
        for palette in ["studio", "slate", "paper", "blueprint", "charcoal"] {
            let yaml = format!(
                "version: 1\nscene:\n  source: part.glb\nrender:\n  background: {palette}\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n"
            );
            let job: JobFile = serde_yaml::from_str(&yaml).unwrap();
            let cfg = job.into_normalized(Path::new(".")).unwrap();
            assert_eq!(cfg.render.background, palette);
            let round_tripped = serde_yaml::to_string(&cfg.render).unwrap();
            let decoded: RenderConfig = serde_yaml::from_str(&round_tripped).unwrap();
            assert_eq!(decoded.background, palette);
        }
        assert!(parse_background_color("neon_purple").is_err());
        assert!(parse_background_color("#12345").is_err());
        assert!(parse_background_color("#1234567").is_err());
        assert!(resolve_background_palette("unknown").is_none());

        let invalid_yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  background: invalid_palette\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(
            serde_yaml::from_str::<JobFile>(invalid_yaml)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
    }

    #[test]
    fn framing_padding_validates_scales_and_round_trips() {
        assert_eq!(framing_padding_scale(0.0).unwrap(), 1.0);
        let s20 = framing_padding_scale(0.2).unwrap();
        let s40 = framing_padding_scale(0.4).unwrap();
        assert!((s20 - 1.25).abs() < 1.0e-6);
        assert!((s40 - (1.0 / 0.6)).abs() < 1.0e-6);
        assert!(1.0 < s20 && s20 < s40);

        for bad in [-0.01, 0.46, 1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(framing_padding_scale(bad).is_err());
        }

        let yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  padding: 0.2\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        let job: JobFile = serde_yaml::from_str(yaml).unwrap();
        let cfg = job.into_normalized(Path::new(".")).unwrap();
        assert_eq!(cfg.render.padding, 0.2);
        assert!((cfg.views[0].padding - 1.1 * 1.25).abs() < 1.0e-6);
        let rt = serde_yaml::to_string(&cfg.render).unwrap();
        let decoded: RenderConfig = serde_yaml::from_str(&rt).unwrap();
        assert_eq!(decoded.padding, 0.2);

        let zero_yaml = "version: 1\nscene:\n  source: part.glb\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        let zero_cfg = serde_yaml::from_str::<JobFile>(zero_yaml)
            .unwrap()
            .into_normalized(Path::new("."))
            .unwrap();
        assert_eq!(zero_cfg.render.padding, 0.0);
        assert_eq!(zero_cfg.views[0].padding, 1.1);

        let unknown_yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  margin: 0.2\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(serde_yaml::from_str::<JobFile>(unknown_yaml).is_err());

        let gap_yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  atlas_columns: 2\n  atlas_gap: 12\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        let gap_cfg = serde_yaml::from_str::<JobFile>(gap_yaml)
            .unwrap()
            .into_normalized(Path::new("."))
            .unwrap();
        assert_eq!(gap_cfg.render.atlas_gap, 12);
        let gap_rt = serde_yaml::to_string(&gap_cfg.render).unwrap();
        let gap_decoded: RenderConfig = serde_yaml::from_str(&gap_rt).unwrap();
        assert_eq!(gap_decoded.atlas_gap, 12);

        let bad_gap_yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  atlas_gap: 65\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(
            serde_yaml::from_str::<JobFile>(bad_gap_yaml)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
    }

    #[test]
    fn orbit_direction_validation_and_yaml_conflicts() {
        let front = orbit_direction(0.0, 0.0);
        let right = orbit_direction(90.0, 0.0);
        let rear = orbit_direction(180.0, 0.0);
        let left = orbit_direction(-90.0, 0.0);
        assert!((front[2] - 1.0).abs() < 1.0e-6);
        assert!((right[0] - 1.0).abs() < 1.0e-6);
        assert!((rear[2] + 1.0).abs() < 1.0e-6);
        assert!((left[0] + 1.0).abs() < 1.0e-6);

        let cfg = OrbitConfig {
            azimuth_degrees: 37.5,
            elevation_degrees: -18.0,
        };
        let a = cfg.expand(CameraKind::Perspective).unwrap();
        let b = cfg.expand(CameraKind::Perspective).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].id, "orbit");
        assert_eq!(a[0].direction, b[0].direction);
        let len = (a[0].direction[0] * a[0].direction[0]
            + a[0].direction[1] * a[0].direction[1]
            + a[0].direction[2] * a[0].direction[2])
            .sqrt();
        assert!((len - 1.0).abs() < 1.0e-6);

        for bad in [
            OrbitConfig {
                azimuth_degrees: f32::NAN,
                elevation_degrees: 20.0,
            },
            OrbitConfig {
                azimuth_degrees: f32::INFINITY,
                elevation_degrees: 20.0,
            },
            OrbitConfig {
                azimuth_degrees: 0.0,
                elevation_degrees: -90.0,
            },
            OrbitConfig {
                azimuth_degrees: 0.0,
                elevation_degrees: 90.0,
            },
            OrbitConfig {
                azimuth_degrees: 0.0,
                elevation_degrees: f32::NAN,
            },
        ] {
            assert!(bad.validate().is_err());
            assert!(bad.expand(CameraKind::Perspective).is_err());
        }

        let yaml = "version: 1\nscene:\n  source: part.glb\nrender:\n  padding: 0.2\norbit:\n  azimuth_degrees: 45.0\n  elevation_degrees: 30.0\n";
        let job: JobFile = serde_yaml::from_str(yaml).unwrap();
        let rt = serde_yaml::to_string(&job.orbit.unwrap()).unwrap();
        let decoded: OrbitConfig = serde_yaml::from_str(&rt).unwrap();
        assert_eq!(decoded, job.orbit.unwrap());
        let normalized = job.into_normalized(Path::new(".")).unwrap();
        assert_eq!(normalized.views.len(), 1);
        assert_eq!(normalized.views[0].id, "orbit");
        assert!((normalized.views[0].padding - 1.1 * 1.25).abs() < 1.0e-6);

        let unknown = "version: 1\nscene:\n  source: part.glb\norbit:\n  azimuth_degrees: 45.0\n  roll: 10.0\n";
        assert!(serde_yaml::from_str::<JobFile>(unknown).is_err());

        let vs_views = "version: 1\nscene:\n  source: part.glb\norbit:\n  azimuth_degrees: 45.0\nviews:\n  - id: iso\n    direction: [1.0, 1.0, 1.0]\n";
        assert!(
            serde_yaml::from_str::<JobFile>(vs_views)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
        let vs_sheet = "version: 1\nscene:\n  source: part.glb\nsheet: contact\norbit:\n  azimuth_degrees: 45.0\n";
        assert!(
            serde_yaml::from_str::<JobFile>(vs_sheet)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
        let vs_turntable = "version: 1\nscene:\n  source: part.glb\nturntable:\n  count: 4\norbit:\n  azimuth_degrees: 45.0\n";
        assert!(
            serde_yaml::from_str::<JobFile>(vs_turntable)
                .unwrap()
                .into_normalized(Path::new("."))
                .is_err()
        );
    }

    #[test]
    fn view_sheet_preset_tokens_expand_deterministically() {
        let cases = [
            ("turnaround", &["front", "right", "rear", "left"][..]),
            (
                "ortho6",
                &["front", "rear", "left", "right", "top", "bottom"][..],
            ),
            ("hero4", &["iso", "front", "right", "top"][..]),
            ("cardinal", &["front", "right", "rear", "left", "iso"][..]),
        ];
        for (token, expected) in cases {
            let first: Vec<&str> = expand_view_token(token)
                .unwrap()
                .into_iter()
                .map(NamedView::id)
                .collect();
            let second: Vec<&str> = expand_view_token(&token.to_ascii_uppercase())
                .unwrap()
                .into_iter()
                .map(NamedView::id)
                .collect();
            assert_eq!(first, expected);
            assert_eq!(second, expected);
        }
        let single = expand_view_token(" back ").unwrap();
        assert_eq!(single, vec![NamedView::Rear]);
    }

    #[test]
    fn view_sheet_preset_tokens_mix_duplicates_and_unknown_rejected() {
        let mixed: Vec<&str> = expand_view_tokens(&["front", "hero4", "front"])
            .unwrap()
            .into_iter()
            .map(NamedView::id)
            .collect();
        assert_eq!(
            mixed,
            vec!["front", "iso", "front", "right", "top", "front"]
        );

        let dup_group: Vec<&str> = expand_view_tokens(&["turnaround", "turnaround"])
            .unwrap()
            .into_iter()
            .map(NamedView::id)
            .collect();
        assert_eq!(dup_group.len(), 8);
        assert_eq!(&dup_group[0..4], &dup_group[4..8]);

        assert!(expand_view_tokens(&["front", "not_a_view"]).is_err());
        assert!(expand_view_token("unknown_sheet").is_err());
    }
}
