mod wgpu_renderer;

use anyhow::Context;
use serde::Serialize;

use crate::{
    camera::PreparedCamera,
    config::{LightingConfig, RenderConfig},
    scene::CompiledScene,
    timing::Timings,
};

pub use wgpu_renderer::WgpuRenderer;

#[derive(Debug, Clone, Serialize)]
pub struct HardwareFingerprint {
    pub backend: String,
    pub adapter: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
}

#[derive(Debug)]
pub struct RenderedImage {
    pub view: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub tiles: Vec<RenderedTile>,
}

/// Deterministic layout metadata for one tile inside a rendered atlas image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenderedTile {
    pub index: usize,
    pub view: String,
    pub column: u32,
    pub row: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Single-owner atlas grid dimensions and ordered tile placements shared by
/// the GPU compositor and `--json` output metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasLayout {
    pub columns: u32,
    pub rows: u32,
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<RenderedTile>,
}

/// Computes deterministic row-major atlas dimensions and per-tile pixel rects.
pub fn compute_atlas_layout(
    view_ids: &[&str],
    tile_width: u32,
    tile_height: u32,
    requested_columns: u32,
) -> anyhow::Result<AtlasLayout> {
    let count = view_ids.len() as u32;
    let columns = requested_columns.min(count).max(1);
    let rows = count.div_ceil(columns);
    let width = tile_width
        .checked_mul(columns)
        .context("atlas width overflowed")?;
    let height = tile_height
        .checked_mul(rows)
        .context("atlas height overflowed")?;
    let tiles = view_ids
        .iter()
        .enumerate()
        .map(|(index, &view)| {
            let column = index as u32 % columns;
            let row = index as u32 / columns;
            RenderedTile {
                index,
                view: view.to_owned(),
                column,
                row,
                x: column * tile_width,
                y: row * tile_height,
                width: tile_width,
                height: tile_height,
            }
        })
        .collect();
    Ok(AtlasLayout {
        columns,
        rows,
        width,
        height,
        tiles,
    })
}

#[derive(Debug)]
pub struct RenderBatch {
    pub images: Vec<RenderedImage>,
    pub timings: Timings,
}

pub trait Renderer {
    fn fingerprint(&self) -> &HardwareFingerprint;

    fn render_views(
        &mut self,
        scene: &CompiledScene,
        cameras: &[PreparedCamera],
        render: &RenderConfig,
        lighting: &LightingConfig,
    ) -> anyhow::Result<RenderBatch>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_layout_assigns_deterministic_row_major_tiles() {
        let views = ["front", "right", "top", "iso"];
        let layout = compute_atlas_layout(&views, 512, 256, 2).unwrap();
        assert_eq!(layout.columns, 2);
        assert_eq!(layout.rows, 2);
        assert_eq!(layout.width, 1024);
        assert_eq!(layout.height, 512);
        assert_eq!(
            layout.tiles,
            vec![
                RenderedTile {
                    index: 0,
                    view: "front".to_owned(),
                    column: 0,
                    row: 0,
                    x: 0,
                    y: 0,
                    width: 512,
                    height: 256,
                },
                RenderedTile {
                    index: 1,
                    view: "right".to_owned(),
                    column: 1,
                    row: 0,
                    x: 512,
                    y: 0,
                    width: 512,
                    height: 256,
                },
                RenderedTile {
                    index: 2,
                    view: "top".to_owned(),
                    column: 0,
                    row: 1,
                    x: 0,
                    y: 256,
                    width: 512,
                    height: 256,
                },
                RenderedTile {
                    index: 3,
                    view: "iso".to_owned(),
                    column: 1,
                    row: 1,
                    x: 512,
                    y: 256,
                    width: 512,
                    height: 256,
                },
            ]
        );
    }

    #[test]
    fn atlas_layout_clamps_columns_and_serializes_deterministically() {
        let views = ["a", "b", "c"];
        let wide = compute_atlas_layout(&views, 64, 64, 10).unwrap();
        assert_eq!(wide.columns, 3);
        assert_eq!(wide.rows, 1);
        assert_eq!(wide.width, 192);
        assert_eq!(wide.height, 64);

        let zero_cols = compute_atlas_layout(&views, 64, 64, 0).unwrap();
        assert_eq!(zero_cols.columns, 1);
        assert_eq!(zero_cols.rows, 3);

        let json_a = serde_json::to_string(&wide.tiles).unwrap();
        let json_b =
            serde_json::to_string(&compute_atlas_layout(&views, 64, 64, 10).unwrap().tiles)
                .unwrap();
        assert_eq!(json_a, json_b);
        let parsed: serde_json::Value = serde_json::from_str(&json_a).unwrap();
        assert_eq!(parsed[2]["index"], 2);
        assert_eq!(parsed[2]["view"], "c");
        assert_eq!(parsed[2]["column"], 2);
        assert_eq!(parsed[2]["row"], 0);
        assert_eq!(parsed[2]["x"], 128);
        assert_eq!(parsed[2]["y"], 0);
        assert_eq!(parsed[2]["width"], 64);
        assert_eq!(parsed[2]["height"], 64);
    }

    #[test]
    fn atlas_layout_rejects_dimension_overflow() {
        let views = ["a", "b"];
        assert!(compute_atlas_layout(&views, u32::MAX, 16, 2).is_err());
        assert!(compute_atlas_layout(&views, 16, u32::MAX, 1).is_err());
    }
}
