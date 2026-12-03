use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use truck_shapeops::boolean::blend_curved::procedural::{
    CurvedTripleCorner, build_variable_radius_canal,
};
use truck_shapeops::boolean::nary::RationalNet;
use truck_shapeops::boolean::proc_geom::{AnalyticSurface, SurfaceDag, SurfaceId};

type P3 = [f64; 3];

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Support {
    Plane {
        origin: P3,
        normal: P3,
        u_axis: P3,
        v_axis: P3,
    },
    Cylinder {
        origin: P3,
        axis: P3,
        u_axis: P3,
        v_axis: P3,
        radius: f64,
        outward_radial: bool,
    },
    Cone {
        apex: P3,
        axis: P3,
        u_axis: P3,
        v_axis: P3,
        half_angle: f64,
        outward_radial: bool,
    },
    Torus {
        center: P3,
        axis: P3,
        u_axis: P3,
        v_axis: P3,
        major_radius: f64,
        minor_radius: f64,
        outward_radial: bool,
    },
    Bicubic {
        grid: [[P3; 4]; 4],
        weights: Option<[[f64; 4]; 4]>,
    },
    Bspline {
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        grid: Vec<Vec<P3>>,
        weights: Option<Vec<Vec<f64>>>,
    },
}

impl Support {
    fn insert(self, dag: &mut SurfaceDag) -> Result<SurfaceId, String> {
        let surface = match self {
            Self::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } => AnalyticSurface::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            },
            Self::Cylinder {
                origin,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => AnalyticSurface::Cylinder {
                origin,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            },
            Self::Cone {
                apex,
                axis,
                u_axis,
                v_axis,
                half_angle,
                outward_radial,
            } => AnalyticSurface::Cone {
                apex,
                axis,
                u_axis,
                v_axis,
                half_angle,
                outward_radial,
            },
            Self::Torus {
                center,
                axis,
                u_axis,
                v_axis,
                major_radius,
                minor_radius,
                outward_radial,
            } => AnalyticSurface::Torus {
                center,
                axis,
                u_axis,
                v_axis,
                major_radius,
                minor_radius,
                outward_radial,
            },
            Self::Bicubic { grid, weights } => {
                let knots = vec![0., 0., 0., 0., 1., 1., 1., 1.];
                let net = RationalNet::from_parts(
                    3,
                    3,
                    knots.clone(),
                    knots,
                    grid.into_iter().flatten().collect(),
                    weights
                        .unwrap_or([[1.; 4]; 4])
                        .into_iter()
                        .flatten()
                        .collect(),
                    vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
                )
                .ok_or_else(|| "invalid bicubic support".to_owned())?;
                return Ok(dag.add_rational(Arc::new(net)));
            }
            Self::Bspline {
                degree_u,
                degree_v,
                knots_u,
                knots_v,
                grid,
                weights,
            } => {
                let nv = grid.len();
                let nu = grid.first().map_or(0, Vec::len);
                if nv == 0 || nu == 0 || grid.iter().any(|row| row.len() != nu) {
                    return Err("bspline support requires a non-empty rectangular grid".to_owned());
                }
                let points: Vec<P3> = grid.into_iter().flatten().collect();
                let flat_weights: Vec<f64> = match weights {
                    Some(w) => {
                        if w.len() != nv || w.iter().any(|row| row.len() != nu) {
                            return Err("bspline weights must match grid shape".to_owned());
                        }
                        w.into_iter().flatten().collect()
                    }
                    None => vec![1.0; nu * nv],
                };
                let net = RationalNet::from_parts(
                    degree_u,
                    degree_v,
                    knots_u,
                    knots_v,
                    points,
                    flat_weights,
                    vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
                )
                .ok_or_else(|| "invalid bspline support".to_owned())?;
                return Ok(dag.add_rational(Arc::new(net)));
            }
        };
        Ok(dag.add_analytic(surface))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corner {
    support: Support,
    sign: f64,
    uv: [f64; 2],
    at_end: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    left: Support,
    right: Support,
    signs: [f64; 2],
    fixed_idx: usize,
    stations: Vec<f64>,
    seed: [f64; 5],
    radius: Vec<f64>,
    corner: Option<Corner>,
}

pub(super) fn solve(raw: &str) -> Result<Value, String> {
    let req: Request = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let i = req.fixed_idx;
    if i >= 4
        || req.radius.is_empty()
        || req.stations.is_empty()
        || !req.stations.windows(2).all(|w| w[0] < w[1])
        || !req.signs.iter().all(|s| s.abs() == 1.)
    {
        return Err(
            "expected a UV index 0..3, polynomial coefficients, increasing stations and unit signs"
                .into(),
        );
    }
    let mut dag = SurfaceDag::new();
    let left = req.left.insert(&mut dag)?;
    let right = req.right.insert(&mut dag)?;
    let sections = build_variable_radius_canal(
        &dag,
        left,
        right,
        (req.signs[0], req.signs[1]),
        i,
        &req.stations,
        req.seed,
        |state| {
            let (mut r, mut dr) = (0., 0.);
            for a in req.radius.iter().rev() {
                dr = dr * state[i] + r;
                r = r * state[i] + a;
            }
            let mut grad = [0.; 5];
            grad[i] = -dr;
            grad[4] = 1.;
            (state[4] - r, grad)
        },
        1e-12,
    )
    .map_err(|e| format!("variable canal: {e:?}"))?;
    let mut corner_data = Value::Null;
    if let Some(c) = req.corner {
        if c.sign.abs() != 1. {
            return Err("corner sign must be +1 or -1".into());
        }
        let third = c.support.insert(&mut dag)?;
        let st = sections[if c.at_end { sections.len() - 1 } else { 0 }]
            .state
            .state;
        let corner = CurvedTripleCorner::build(
            &dag,
            [left, right, third],
            [req.signs[0], req.signs[1], c.sign],
            st[4],
            [[st[0], st[1]], [st[2], st[3]], c.uv],
            1e-12,
        )
        .map_err(|e| format!("triple corner: {e:?}"))?;
        corner_data = json!({"center":corner.corner.center,"radius":st[4],"contacts":corner.corner.contacts,
            "uvs":corner.corner.uvs,"spine_seeds":corner.inherited_spine_seeds,
            "arcs":corner.boundary_arcs.map(|a|json!({"start":a.start_contact,"end":a.end_contact,"normal":a.plane_normal,"angle":a.span_angle}))});
    }
    let rows: Vec<_> = sections
        .iter()
        .map(|s| {
            json!({"state":s.state.state,
      "center":s.state.center,"contacts":[s.state.contact_left,s.state.contact_right],
      "circle_center":s.circle_center,"circle_radius":s.circle_radius,"e0":s.e0,"e1":s.e1,
      "angle":s.span_angle,"residual":s.state.residual})
        })
        .collect();
    Ok(json!({"grade":"float_decided","sections":rows,"corner":corner_data}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn impeller_root_contact() {
        let result = solve(include_str!("../tests/fixtures/impeller_root.json")).unwrap();
        let rows = result["sections"].as_array().unwrap();
        assert_eq!(rows.len(), 28);
        for row in rows {
            assert!(row["residual"].as_f64().unwrap() < 1e-10);
            let center = &row["center"];
            for contact in row["contacts"].as_array().unwrap() {
                let d = (0..3)
                    .map(|i| (center[i].as_f64().unwrap() - contact[i].as_f64().unwrap()).powi(2))
                    .sum::<f64>()
                    .sqrt();
                assert!((d - row["state"][4].as_f64().unwrap()).abs() < 1e-10);
            }
        }
    }
}
