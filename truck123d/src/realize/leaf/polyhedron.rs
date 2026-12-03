#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The recorded closed polyhedron leaf.
//!
//! The recorder authors the topology (one vertex list, planar convex loops,
//! outward counter-clockwise), so this family only re-audits it and copies it
//! into `K`: every loop edge is the same edge object for both faces that use
//! it (identity by vertex pair). The authored boundary is the solid itself,
//! so the volume bracket is the exact polyhedral volume plus summation slack.

use std::collections::{HashMap, HashSet};

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::RationalNet;

use crate::bd_bridge::{SolidSpec, polyhedron_validate_with_curved, polyhedron_volume_raw};

use super::{AuthoredK, Cause, EdgeGeom, LeafBuilt, refuse};

/// Builds the polyhedron / B-rep boundary `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    let SolidSpec::Polyhedron {
        vertices,
        faces,
        nets,
        face_nets,
    } = spec
    else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "polyhedron builder dispatched a non-polyhedron recipe",
        ));
    };
    let mut binding_by_face: HashMap<usize, usize> = HashMap::with_capacity(face_nets.len());
    let mut curved_faces: HashSet<usize> = HashSet::with_capacity(face_nets.len());
    for (bi, bind) in face_nets.iter().enumerate() {
        if bind.face >= faces.len() {
            return Err(refuse(
                RefusalKind::WindingAuditFailed,
                "face_net binding references face out of range",
            ));
        }
        if bind.net >= nets.len() {
            return Err(refuse(
                RefusalKind::WindingAuditFailed,
                "face_net binding references net out of range",
            ));
        }
        if bind.loop_uv.len() != faces[bind.face].len() {
            return Err(refuse(
                RefusalKind::WindingAuditFailed,
                "face_net loop_uv length must match face vertex loop length",
            ));
        }
        binding_by_face.insert(bind.face, bi);
        curved_faces.insert(bind.face);
    }
    let chi = polyhedron_validate_with_curved(vertices, faces, &curved_faces)
        .map_err(|detail| refuse(RefusalKind::WindingAuditFailed, &detail))?;
    let mut k = AuthoredK::default();
    let ids: Vec<usize> = vertices.iter().map(|p| k.vertex(*p)).collect();
    for (fi, face) in faces.iter().enumerate() {
        let loop_: Vec<usize> = face.iter().map(|&i| ids[i]).collect();
        if let Some(&bi) = binding_by_face.get(&fi) {
            let bind = &face_nets[bi];
            let spec_net = &nets[bind.net];
            let weights = if spec_net.weights.is_empty() {
                vec![1.0; spec_net.points.len()]
            } else {
                spec_net.weights.clone()
            };
            let net = RationalNet::from_parts(
                spec_net.degree_u,
                spec_net.degree_v,
                spec_net.knots_u.clone(),
                spec_net.knots_v.clone(),
                spec_net.points.clone(),
                weights,
                bind.loop_uv.clone(),
            )
            .ok_or_else(|| {
                refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid rational B-spline net attached to B-rep face",
                )
            })?;
            k.face_with_net(&loop_, &vec![EdgeGeom::Spline; loop_.len()], Some(net));
        } else {
            k.face(&loop_, &vec![EdgeGeom::Line; loop_.len()]);
        }
    }
    let vol = polyhedron_volume_raw(vertices, faces);
    let slack = if curved_faces.is_empty() {
        vol.abs() * f64::EPSILON * 256.0
    } else {
        vol.abs() * 0.25 + 1.0
    };
    Ok(LeafBuilt {
        k,
        chi,
        volume: [vol - slack, vol + slack],
        probes: Vec::new(),
    })
}
