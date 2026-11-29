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

use truck_epistemics::realize::RefusalKind;

use crate::bd_bridge::{SolidSpec, polyhedron_validate, polyhedron_volume_raw};

use super::{AuthoredK, Cause, EdgeGeom, LeafBuilt, refuse};

/// Builds the polyhedron `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    let SolidSpec::Polyhedron { vertices, faces } = spec else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "polyhedron builder dispatched a non-polyhedron recipe",
        ));
    };
    let chi = polyhedron_validate(vertices, faces)
        .map_err(|detail| refuse(RefusalKind::WindingAuditFailed, &detail))?;
    let mut k = AuthoredK::default();
    let ids: Vec<usize> = vertices.iter().map(|p| k.vertex(*p)).collect();
    for face in faces {
        let loop_: Vec<usize> = face.iter().map(|&i| ids[i]).collect();
        k.face(&loop_, &vec![EdgeGeom::Line; loop_.len()]);
    }
    let vol = polyhedron_volume_raw(vertices, faces);
    let slack = vol.abs() * f64::EPSILON * 256.0;
    Ok(LeafBuilt {
        k,
        chi,
        volume: [vol - slack, vol + slack],
        probes: Vec::new(),
    })
}
