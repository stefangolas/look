use glam::{Mat4, Vec3};

use crate::{
    config::{CameraKind, ViewConfig},
    scene::Bounds,
};

#[derive(Debug, Clone)]
pub struct PreparedCamera {
    pub id: String,
    pub view_projection: Mat4,
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
}

pub fn prepare_camera(view: &ViewConfig, bounds: &Bounds, resolution: [u32; 2]) -> PreparedCamera {
    let center = bounds.center();
    let radius = (bounds.size().length() * 0.5).max(1.0e-3);
    let direction = Vec3::from_array(view.direction)
        .try_normalize()
        .unwrap_or(Vec3::new(1.0, 1.0, 1.0).normalize());
    let configured_up = view.up.map(Vec3::from_array);
    let up = configured_up.unwrap_or_else(|| {
        if direction.dot(Vec3::Y).abs() > 0.98 {
            if direction.y > 0.0 {
                Vec3::NEG_Z
            } else {
                Vec3::Z
            }
        } else {
            Vec3::Y
        }
    });
    let aspect = resolution[0] as f32 / resolution[1] as f32;

    let (position, projection) = match view.kind {
        CameraKind::Perspective => {
            let vertical_half = (view.fov_degrees.to_radians() * 0.5).max(0.01);
            let horizontal_half = (vertical_half.tan() * aspect).atan();
            let limiting_half = vertical_half.min(horizontal_half);
            let distance = radius * view.padding / limiting_half.sin().max(0.01);
            let position = center + direction * distance;
            let near = (distance - radius * view.padding * 1.5).max(radius * 1.0e-4);
            let far = distance + radius * view.padding * 2.0;
            (
                position,
                Mat4::perspective_rh(view.fov_degrees.to_radians(), aspect, near, far),
            )
        }
        CameraKind::Orthographic => {
            let forward = -direction;
            let right = forward.cross(up).try_normalize().unwrap_or(Vec3::X);
            let camera_up = right.cross(forward).try_normalize().unwrap_or(Vec3::Y);
            let min = Vec3::from_array(bounds.min);
            let max = Vec3::from_array(bounds.max);
            let mut projected_half_width = 0.0_f32;
            let mut projected_half_height = 0.0_f32;
            for x in [min.x, max.x] {
                for y in [min.y, max.y] {
                    for z in [min.z, max.z] {
                        let offset = Vec3::new(x, y, z) - center;
                        projected_half_width = projected_half_width.max(offset.dot(right).abs());
                        projected_half_height =
                            projected_half_height.max(offset.dot(camera_up).abs());
                    }
                }
            }
            let half_height = projected_half_height
                .max(projected_half_width / aspect)
                .max(1.0e-4)
                * view.padding;
            let half_width = half_height * aspect;
            let distance = radius * 3.0;
            let position = center + direction * distance;
            (
                position,
                Mat4::orthographic_rh(
                    -half_width,
                    half_width,
                    -half_height,
                    half_height,
                    radius * 0.01,
                    radius * 8.0,
                ),
            )
        }
    };
    let view_matrix = Mat4::look_at_rh(position, center, up);
    PreparedCamera {
        id: view.id.clone(),
        view_projection: projection * view_matrix,
        position: position.to_array(),
        target: center.to_array(),
        up: up.to_array(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CameraKind, NamedView, ViewConfig};

    #[test]
    fn camera_matrices_are_finite() {
        let bounds = Bounds {
            min: [-1.0; 3],
            max: [1.0; 3],
        };
        let camera = prepare_camera(
            &ViewConfig::named(NamedView::Iso, CameraKind::Perspective),
            &bounds,
            [1024, 768],
        );
        assert!(camera.view_projection.is_finite());
    }

    #[test]
    fn orthographic_fit_uses_projected_bounds_not_diagonal_radius() {
        let bounds = Bounds {
            min: [-0.5; 3],
            max: [0.5; 3],
        };
        let camera = prepare_camera(
            &ViewConfig::named(NamedView::Front, CameraKind::Orthographic),
            &bounds,
            [512, 512],
        );
        let corner = camera.view_projection * Vec3::new(0.5, 0.5, 0.5).extend(1.0);
        let ndc = corner.truncate() / corner.w;
        assert!((ndc.x - 1.0 / 1.1).abs() < 1.0e-4);
        assert!((ndc.y - 1.0 / 1.1).abs() < 1.0e-4);
    }

    #[test]
    fn named_views_are_deterministic_and_finite() {
        let bounds = Bounds {
            min: [-2.0, -1.0, -0.5],
            max: [2.0, 1.0, 0.5],
        };
        for kind in [CameraKind::Perspective, CameraKind::Orthographic] {
            for view in [
                NamedView::Front,
                NamedView::Rear,
                NamedView::Left,
                NamedView::Right,
                NamedView::Top,
                NamedView::Bottom,
                NamedView::Iso,
                NamedView::Hero,
                NamedView::HeroLeft,
                NamedView::LowAngle,
                NamedView::QuarterTop,
            ] {
                let cfg = ViewConfig::named(view, kind);
                let first = prepare_camera(&cfg, &bounds, [800, 600]);
                let second = prepare_camera(&cfg, &bounds, [800, 600]);
                assert_eq!(first.id, view.id());
                assert_eq!(first.view_projection, second.view_projection);
                assert_eq!(first.position, second.position);
                assert_eq!(first.target, second.target);
                assert_eq!(first.up, second.up);
                assert!(first.view_projection.is_finite());
            }
        }
    }

    #[test]
    fn degenerate_bounds_and_zero_direction_remain_finite() {
        let bounds = Bounds {
            min: [1.0, 2.0, 3.0],
            max: [1.0, 2.0, 3.0],
        };
        let mut view = ViewConfig::named(NamedView::Iso, CameraKind::Perspective);
        view.direction = [0.0, 0.0, 0.0];
        let camera = prepare_camera(&view, &bounds, [512, 512]);
        assert!(camera.view_projection.is_finite());
    }

    #[test]
    fn view_sheets_frame_deterministically_for_both_camera_kinds() {
        use crate::config::ViewSheet;

        let bounds = Bounds {
            min: [-1.5, -1.0, -0.75],
            max: [1.5, 1.0, 0.75],
        };
        for sheet in [
            ViewSheet::Contact,
            ViewSheet::HeroQuad,
            ViewSheet::Ortho6,
            ViewSheet::Turnaround,
        ] {
            for kind in [CameraKind::Perspective, CameraKind::Orthographic] {
                for &view in sheet.views() {
                    let cfg = ViewConfig::named(view, kind);
                    let a = prepare_camera(&cfg, &bounds, [512, 512]);
                    let b = prepare_camera(&cfg, &bounds, [512, 512]);
                    assert!(a.view_projection.is_finite());
                    assert_eq!(a.view_projection, b.view_projection);
                }
            }
        }
    }

    #[test]
    fn turntable_views_frame_deterministically_with_stable_order() {
        use crate::config::TurntableConfig;

        let bounds = Bounds {
            min: [-1.0, -0.5, -1.0],
            max: [1.0, 0.5, 1.0],
        };
        let cfg = TurntableConfig {
            count: 6,
            elevation_degrees: 25.0,
        };
        let views = cfg.expand(CameraKind::Perspective).unwrap();
        let first: Vec<_> = views
            .iter()
            .map(|view| prepare_camera(view, &bounds, [512, 512]))
            .collect();
        let second: Vec<_> = views
            .iter()
            .map(|view| prepare_camera(view, &bounds, [512, 512]))
            .collect();
        assert_eq!(first.len(), 6);
        for (index, (a, b)) in first.iter().zip(second.iter()).enumerate() {
            assert_eq!(a.id, format!("turntable_{index:02}"));
            assert!(a.view_projection.is_finite());
            assert_eq!(a.view_projection, b.view_projection);
            assert_eq!(a.position, b.position);
        }
    }

    #[test]
    fn framing_padding_scales_distance_monotonically_and_zero_is_identity() {
        use crate::config::apply_framing_padding;

        let bounds = Bounds {
            min: [-1.0; 3],
            max: [1.0; 3],
        };
        let base_view = ViewConfig::named(NamedView::Iso, CameraKind::Perspective);
        let mut zero_views = vec![base_view.clone()];
        apply_framing_padding(&mut zero_views, 0.0).unwrap();
        let cam_base = prepare_camera(&base_view, &bounds, [512, 512]);
        let cam_zero = prepare_camera(&zero_views[0], &bounds, [512, 512]);
        assert_eq!(cam_base.view_projection, cam_zero.view_projection);
        assert_eq!(cam_base.position, cam_zero.position);

        let mut padded_views = vec![base_view];
        apply_framing_padding(&mut padded_views, 0.25).unwrap();
        let cam_padded = prepare_camera(&padded_views[0], &bounds, [512, 512]);
        let d_base = Vec3::from_array(cam_base.position).length();
        let d_padded = Vec3::from_array(cam_padded.position).length();
        assert!(d_padded > d_base);
        let expected_ratio = 1.0 / (1.0 - 0.25_f32);
        assert!((d_padded / d_base - expected_ratio).abs() < 1.0e-5);
    }

    #[test]
    fn orbit_view_frames_deterministically() {
        use crate::config::OrbitConfig;

        let bounds = Bounds {
            min: [-1.0; 3],
            max: [1.0; 3],
        };
        let views = OrbitConfig {
            azimuth_degrees: -40.0,
            elevation_degrees: 22.0,
        }
        .expand(CameraKind::Perspective)
        .unwrap();
        let a = prepare_camera(&views[0], &bounds, [512, 512]);
        let b = prepare_camera(&views[0], &bounds, [512, 512]);
        assert!(a.view_projection.is_finite());
        assert_eq!(a.view_projection, b.view_projection);
        assert_eq!(a.position, b.position);
    }
}
