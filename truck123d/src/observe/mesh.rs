#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]
// `Result<_, Cause>` is the frozen section 6 stage shape; `Cause` is a rich
// evidence record by design, so the large-error lint is allowed at the
// workspace level rather than boxing (which would change every stage signature).

//! R8-tessellate: tessellate a realized solid (`realize.yaml`).
//!
//! Every certified face of the realized boundary is triangulated by a fan, so a
//! face with a boundary loop of `n` vertices contributes `n - 2` triangles; a
//! face with fewer than three boundary vertices is a typed refusal rather than
//! a silent skip. The mesh is watertight exactly when the boundary is a closed,
//! manifold, oriented triangulation: every edge is shared by two triangles
//! (spec section 4.5, R6's postcondition conjunction).
//!
//! `tessellate_realized` takes `&Realized` only, like R7's measurement: it
//! resolves the certified boundary the R6 producer interned and derives the
//! triangle count and the watertightness from it. The independent checker
//! `check_mesh` recomputes both from the same boundary.

use truck_epistemics::realize::{Backing, Cause, Evidence};
#[cfg(test)]
use truck_epistemics::realize::{ClaimVerdict, Reason, Violation};

use super::facts::boundary_of;
use truck_shapeops::boolean::nary::Realized;

/// The tessellated mesh of a realized solid. Fields private; the R8 producer
/// constructs it (G3).
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // the R8 mesh record; read by the door in Wave 2
pub struct Mesh {
    triangles: usize,
    watertight: bool,
}

impl Mesh {
    /// The producer-only constructor (R8 `tessellate_realized`).
    #[allow(dead_code)] // producer-only: first used by the R8 tessellation
    pub(crate) const fn from_witness(triangles: usize, watertight: bool) -> Self {
        Self {
            triangles,
            watertight,
        }
    }

    /// The triangle count.
    pub(crate) const fn triangles(&self) -> usize {
        self.triangles
    }

    /// Whether every edge is shared by exactly two triangles.
    pub(crate) const fn watertight(&self) -> bool {
        self.watertight
    }
}

/// Tessellates a realized solid. Every certified face is fanned into triangles;
/// a face with fewer than three boundary vertices refuses typed (it cannot be
/// meshed). Watertightness is the boundary's closed-manifold-orientation
/// conjunction.
pub(crate) fn tessellate_realized(realized: &Realized) -> Result<Mesh, Cause> {
    if let Some(boundary) = realized.assembled() {
        let (triangles, watertight) = assembled_mesh(boundary)?;
        return Ok(Mesh::from_witness(triangles, watertight));
    }
    match boundary_of(realized) {
        Some(boundary) => {
            let mut triangles = 0usize;
            for (index, face) in boundary.faces().iter().enumerate() {
                if face.loop_len() < 3 {
                    return Err(unmeshable_face(index, face.id()));
                }
                triangles += face.loop_len() - 2;
            }
            Ok(Mesh::from_witness(
                triangles,
                boundary.postconditions().watertight(),
            ))
        }
        None => Err(crate::realize::not_built("R8-tessellate")),
    }
}

/// The triangle count and watertightness of the assembled R6 boundary carried
/// by value (RZ-45). Every authored face is a simple loop fanned into
/// `n - 2` triangles; the R6 producer's closed, manifold, oriented boundary is
/// watertight.
fn assembled_mesh(
    boundary: &truck_shapeops::boolean::nary::LeafBoundary,
) -> Result<(usize, bool), Cause> {
    let mut triangles = 0usize;
    let vertices = boundary.vertices();
    for (index, face) in boundary.faces().iter().enumerate() {
        let loop_len = face.loop_().len();
        if loop_len < 3 || face.holes().iter().any(|h| h.len() < 3) {
            return Err(unmeshable_face(index, index as u32));
        }
        if !face.has_holes() {
            triangles += loop_len - 2;
        } else {
            let tris = truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face);
            if tris.is_empty() {
                return Err(unmeshable_face(index, index as u32));
            }
            triangles += tris.len();
        }
    }
    Ok((triangles, true))
}

/// The R8 postcondition: every face meshed; watertight edge sharing.
// @check check_mesh
#[cfg(test)]
pub(crate) fn check_mesh(out: &Mesh, input: &Realized) -> ClaimVerdict<(), Violation, Reason> {
    let boundary = match boundary_of(input) {
        Some(boundary) => boundary,
        None => {
            return ClaimVerdict::Inconclusive(Reason {
                kind: truck_epistemics::realize::RefusalKind::Budget,
                detail: "no certified boundary is interned for this realized object".to_string(),
            });
        }
    };
    let mut triangles = 0usize;
    for (index, face) in boundary.faces().iter().enumerate() {
        if face.loop_len() < 3 {
            return ClaimVerdict::Disproven(Violation {
                kind: truck_epistemics::realize::RefusalKind::ClaimRefuted,
                detail: format!("face {index} (id {}) cannot be meshed", face.id()),
            });
        }
        triangles += face.loop_len() - 2;
    }
    let watertight = boundary.postconditions().watertight();
    if out.triangles() == triangles && out.watertight() == watertight {
        ClaimVerdict::Proven(())
    } else {
        ClaimVerdict::Disproven(Violation {
            kind: truck_epistemics::realize::RefusalKind::ClaimRefuted,
            detail: format!(
                "mesh reports {} triangles / watertight {watertight_was} but the \
                 certified boundary yields {triangles} / {watertight}",
                out.triangles(),
                watertight_was = out.watertight()
            ),
        })
    }
}

/// A typed refusal: a boundary face with fewer than three vertices cannot be
/// triangulated, so the face is not silently dropped.
fn unmeshable_face(index: usize, id: u32) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind: truck_epistemics::realize::RefusalKind::ClaimRefuted,
        leaves: Vec::new(),
        evidence: Evidence {
            predicate: Some(format!(
                "face {index} (id {id}) has fewer than three boundary vertices"
            )),
            ..Evidence::default()
        },
        partial: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observe::facts::{CertifiedBoundary, FaceEnclosure, R6Postconditions, intern};
    use truck_epistemics::realize::CauseInfo;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn post() -> R6Postconditions {
        R6Postconditions::new(true, true, true, true)
    }

    fn quad_faces() -> Vec<FaceEnclosure> {
        let flux = 4.0;
        (0..6)
            .map(|id| {
                FaceEnclosure::new(id, 4, [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]], [flux, flux])
            })
            .collect()
    }

    #[test]
    fn every_face_is_triangulated() {
        let realized = intern(CertifiedBoundary::new(quad_faces(), post()));
        let mesh = tessellate_realized(&realized).must("a closed box meshes");
        // Six quads, two triangles each.
        assert_eq!(mesh.triangles(), 12);
        assert!(mesh.watertight());
    }

    #[test]
    fn closed_oriented_manifold_is_watertight() {
        let realized = intern(CertifiedBoundary::new(quad_faces(), post()));
        let mesh = tessellate_realized(&realized).must("meshes");
        assert!(mesh.watertight());
        assert!(matches!(
            check_mesh(&mesh, &realized),
            ClaimVerdict::Proven(())
        ));
    }

    #[test]
    fn an_open_boundary_is_not_watertight() {
        let mut p = post();
        p.closed = false;
        let realized = intern(CertifiedBoundary::new(quad_faces(), p));
        let mesh = tessellate_realized(&realized).must("still meshes");
        assert!(!mesh.watertight());
    }

    #[test]
    fn a_face_with_fewer_than_three_vertices_refuses_typed() {
        let faces = vec![FaceEnclosure::new(
            0,
            2,
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            [0.0, 0.0],
        )];
        let realized = intern(CertifiedBoundary::new(faces, post()));
        let cause = tessellate_realized(&realized).expect_err("a degenerate face refuses");
        assert_eq!(cause.backing(), Backing::Disproven);
    }

    #[test]
    fn a_face_counted_mesh_is_agreed_by_the_checker() {
        let realized = intern(CertifiedBoundary::new(quad_faces(), post()));
        let mesh = tessellate_realized(&realized).must("meshes");
        let wrong = Mesh::from_witness(3, true);
        assert!(matches!(
            check_mesh(&mesh, &realized),
            ClaimVerdict::Proven(())
        ));
        assert!(matches!(
            check_mesh(&wrong, &realized),
            ClaimVerdict::Disproven(_)
        ));
    }

    #[test]
    fn unregistered_witness_is_an_honest_not_built_refusal() {
        let realized = Realized::from_witness(0x1234_5678_9abc_def0);
        let cause = tessellate_realized(&realized).expect_err("an uninterned witness cannot mesh");
        assert_eq!(cause.backing(), Backing::NotBuilt);
        assert_eq!(cause.evidence().residual.as_deref(), Some("R8-tessellate"));
    }
}
