#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]
// `Result<_, Cause>` is the frozen section 6 stage shape; `Cause` is a rich
// evidence record by design, so the large-error lint is allowed here rather
// than boxing (which would change every stage signature). Same disposition as
// `truck-epistemics::realize` and `realize/mod.rs`.
#![allow(clippy::result_large_err)]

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
//! [`check_mesh`] recomputes both from the same boundary.

use std::cell::OnceCell;

use truck_epistemics::realize::{Backing, Cause, ClaimVerdict, Evidence, Reason, Violation};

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

/// Demand-driven R8 observation handle: enforces boundary presence and the
/// cheap `O(faces)` `< 3` loop-length check up front without running
/// ear-clipping or fan triangulation, deferring full [`Mesh`] construction
/// until forced (for example by stage validation under `LOOK_TRACE=1` or
/// `cfg(test)`).
pub(crate) struct DeferredMesh<'a> {
    realized: &'a Realized,
    cached: OnceCell<Result<Mesh, Cause>>,
}

impl<'a> DeferredMesh<'a> {
    fn new(realized: &'a Realized) -> Self {
        Self {
            realized,
            cached: OnceCell::new(),
        }
    }

    /// Materializes the R8 [`Mesh`] on demand, caching the outcome.
    pub(crate) fn force(&self) -> Result<&Mesh, &Cause> {
        self.cached
            .get_or_init(|| tessellate_realized(self.realized))
            .as_ref()
    }
}

/// Cheap `O(faces)` R8 admissibility check: every face (outer loop and any hole
/// loop) must carry at least three boundary vertices. Refuses with
/// [`unmeshable_face`] without running ear-clipping or fan triangulation.
pub(crate) fn check_meshable(realized: &Realized) -> Result<(), Cause> {
    if let Some(boundary) = realized.assembled() {
        for (index, face) in boundary.faces().iter().enumerate() {
            if face.loop_().len() < 3 || face.holes().iter().any(|h| h.len() < 3) {
                return Err(unmeshable_face(index, index as u32));
            }
        }
        return Ok(());
    }
    match boundary_of(realized) {
        Some(boundary) => {
            for (index, face) in boundary.faces().iter().enumerate() {
                if face.loop_len() < 3 {
                    return Err(unmeshable_face(index, face.id()));
                }
            }
            Ok(())
        }
        None => Err(crate::realize::not_built("R8-tessellate")),
    }
}

/// Prepares a demand-driven R8 observation for `realized` while preserving
/// identical `unmeshable_face` refusal semantics in `O(faces)`.
pub(crate) fn observe_mesh_demand(realized: &Realized) -> Result<DeferredMesh<'_>, Cause> {
    check_meshable(realized)?;
    Ok(DeferredMesh::new(realized))
}

/// Tessellates a realized solid. Every certified face is fanned into triangles;
/// a face with fewer than three boundary vertices refuses typed (it cannot be
/// meshed). Watertightness is the boundary's closed-manifold-orientation
/// conjunction.
pub(crate) fn tessellate_realized(realized: &Realized) -> Result<Mesh, Cause> {
    let timer = crate::realize::StageTimer::start("R8.mesh.tessellate");
    let out = if let Some(boundary) = realized.assembled() {
        assembled_mesh(boundary)
            .map(|(triangles, watertight)| Mesh::from_witness(triangles, watertight))
    } else {
        match boundary_of(realized) {
            Some(boundary) => {
                let mut triangles = 0usize;
                let mut err = None;
                for (index, face) in boundary.faces().iter().enumerate() {
                    if face.loop_len() < 3 {
                        err = Some(unmeshable_face(index, face.id()));
                        break;
                    }
                    triangles += face.loop_len() - 2;
                }
                match err {
                    Some(cause) => Err(cause),
                    None => Ok(Mesh::from_witness(
                        triangles,
                        boundary.postconditions().watertight(),
                    )),
                }
            }
            None => Err(crate::realize::not_built("R8-tessellate")),
        }
    };
    if out.is_ok() {
        timer.finish("");
    }
    out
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
#[allow(dead_code)] // registered by G2 tag; wired by the RZ-25 checker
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
        let mesh = tessellate_realized(&realized).expect("a closed box meshes");
        // Six quads, two triangles each.
        assert_eq!(mesh.triangles(), 12);
        assert!(mesh.watertight());
    }

    #[test]
    fn closed_oriented_manifold_is_watertight() {
        let realized = intern(CertifiedBoundary::new(quad_faces(), post()));
        let mesh = tessellate_realized(&realized).expect("meshes");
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
        let mesh = tessellate_realized(&realized).expect("still meshes");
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
        let mesh = tessellate_realized(&realized).expect("meshes");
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

    #[test]
    fn observe_mesh_demand_preserves_unmeshable_face_without_eager_triangulation() {
        let valid = intern(CertifiedBoundary::new(quad_faces(), post()));
        let deferred = observe_mesh_demand(&valid).expect("valid boundary passes loop check");
        assert!(
            deferred.cached.get().is_none(),
            "demand preparation must not eagerly triangulate"
        );
        assert_eq!(
            deferred.force().expect("forced mesh").triangles(),
            12,
            "forced mesh matches eager tessellation"
        );

        let degenerate = intern(CertifiedBoundary::new(
            vec![FaceEnclosure::new(
                7,
                2,
                [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                [0.0, 0.0],
            )],
            post(),
        ));
        let eager_err = tessellate_realized(&degenerate).expect_err("eager refuses");
        let demand_err = match observe_mesh_demand(&degenerate) {
            Ok(_) => panic!("demand must refuse <3-vertex face"),
            Err(err) => err,
        };
        assert_eq!(demand_err.backing(), eager_err.backing());
        assert_eq!(demand_err.kind(), eager_err.kind());
        assert_eq!(
            demand_err.evidence().predicate,
            eager_err.evidence().predicate
        );

        let unbuilt = Realized::from_witness(0x1234_5678_9abc_def0);
        let not_built_err = match observe_mesh_demand(&unbuilt) {
            Ok(_) => panic!("unbuilt witness must refuse"),
            Err(err) => err,
        };
        assert_eq!(not_built_err.backing(), Backing::NotBuilt);
        assert_eq!(
            not_built_err.evidence().residual.as_deref(),
            Some("R8-tessellate")
        );
    }
}
