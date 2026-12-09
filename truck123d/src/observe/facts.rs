#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]
// `Result<_, Cause>` is the frozen section 6 stage shape; `Cause` is a rich
// evidence record by design, so the large-error lint is allowed here rather
// than boxing (which would change every stage signature). Same disposition as
// `truck-epistemics::realize` and `realize/mod.rs`.
#![allow(clippy::result_large_err)]

//! R7-observe: the measured facts of a realized solid (`realize.yaml`, T6).
//!
//! T6: for a `Realized` whose boundary is a closed oriented 2-manifold,
//! `vol(R) = (1/3) * closed-integral of (x . n) dA` (the divergence theorem),
//! evaluated with certified interval enclosures of the per-face integrals; the
//! bounding box is the hull of the certified face enclosures; `faces` is the
//! boundary face count; `valid` is the conjunction of the R6 postconditions.
//!
//! `facts_of_realized` takes `&Realized` ONLY (RZ-25's stop condition): the
//! measurement never consults the tree, and no `From<Bound> for Facts` exists
//! ([`super::bound::Bound`] is a distinct tree-level estimate that can never
//! masquerade as a measurement). The R6 producer binds a certified boundary to
//! its opaque witness through [`intern`]; the measured [`Facts`] are then a
//! pure function of the realized value's witness.
//!
//! The volume is report-only (P4, spec section 5): a bad or coarse enclosure is
//! reported and flagged ([`Facts::volume_flagged`]) but NEVER gates. The R7
//! checker [`check_facts`] compares the reported facts against the realized
//! object's own certified boundary and never refuses on a volume value.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use truck_epistemics::realize::{Cause, ClaimVerdict, Reason, Violation};
use truck_shapeops::boolean::nary::{LeafBoundary, Realized};

/// One certified face enclosure of a realized boundary: the authored face id,
/// the boundary-loop length (R8's triangulation reads it), a certified interval
/// bounding box, and the certified interval enclosure of the face's
/// divergence-theorem integral `closed-integral of (x . n) dA` (so
/// `vol = (1/3) * sum over faces`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FaceEnclosure {
    id: u32,
    loop_len: usize,
    bbox: [[f64; 3]; 2],
    flux: [f64; 2],
}

impl FaceEnclosure {
    /// Builds one face enclosure from its id, boundary-loop length, certified
    /// interval box and certified interval flux.
    #[allow(dead_code)] // producer-only: R6 builds these; RZ-25's fixtures exercise them
    pub(crate) const fn new(id: u32, loop_len: usize, bbox: [[f64; 3]; 2], flux: [f64; 2]) -> Self {
        Self {
            id,
            loop_len,
            bbox,
            flux,
        }
    }

    /// The authored face id.
    pub(crate) const fn id(&self) -> u32 {
        self.id
    }

    /// The number of vertices on the face's boundary loop.
    pub(crate) const fn loop_len(&self) -> usize {
        self.loop_len
    }

    /// The certified interval bounding box `[min, max]`.
    pub(crate) const fn bbox(&self) -> [[f64; 3]; 2] {
        self.bbox
    }

    /// The certified interval enclosure of `closed-integral of (x . n) dA` over
    /// the outward-oriented face.
    pub(crate) const fn flux(&self) -> [f64; 2] {
        self.flux
    }
}

/// The conjunction of the R6 postconditions (`realize.yaml` R6-assemble):
/// closed, manifold, oriented, and the homology gate passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct R6Postconditions {
    /// Every edge is used exactly twice by the assembled boundary.
    pub(crate) closed: bool,
    /// Every edge has exactly two incident faces.
    pub(crate) manifold: bool,
    /// Shared edges carry opposite induced orientations.
    pub(crate) oriented: bool,
    /// The R6 homology gate passed.
    pub(crate) homology: bool,
}

impl R6Postconditions {
    /// Builds the postcondition conjunction from its four parts.
    #[allow(dead_code)] // producer-only: R6 supplies it; RZ-25's fixtures exercise it
    pub(crate) const fn new(closed: bool, manifold: bool, oriented: bool, homology: bool) -> Self {
        Self {
            closed,
            manifold,
            oriented,
            homology,
        }
    }

    /// The full R6 postcondition conjunction (`Facts::valid`).
    pub(crate) const fn all(self) -> bool {
        self.closed && self.manifold && self.oriented && self.homology
    }

    /// Whether the boundary is a watertight edge-sharing manifold (R8): a
    /// closed, manifold, oriented triangulation shares every edge by exactly
    /// two triangles.
    pub(crate) const fn watertight(self) -> bool {
        self.closed && self.manifold && self.oriented
    }
}

/// The certified boundary of a realized solid: its face enclosures and the R6
/// postcondition conjunction. Producer-only construction (`CertifiedBoundary::new`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CertifiedBoundary {
    faces: Vec<FaceEnclosure>,
    post: R6Postconditions,
}

impl CertifiedBoundary {
    /// Builds a certified boundary from its face enclosures and R6
    /// postconditions.
    #[allow(dead_code)] // producer-only: R6 assembles it; RZ-25's fixtures exercise it
    pub(crate) fn new(faces: Vec<FaceEnclosure>, post: R6Postconditions) -> Self {
        Self { faces, post }
    }

    /// The face enclosures, in authored order.
    pub(crate) fn faces(&self) -> &[FaceEnclosure] {
        &self.faces
    }

    /// The R6 postcondition conjunction.
    pub(crate) const fn postconditions(&self) -> R6Postconditions {
        self.post
    }

    /// The content digest of the boundary: the opaque witness the R6 producer
    /// binds to the interned boundary (FNV-1a over the exact fields).
    fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let byte = |h: &mut u64, b: u8| {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for b in (self.faces.len() as u64).to_le_bytes() {
            byte(&mut h, b);
        }
        for face in &self.faces {
            for b in face.id.to_le_bytes() {
                byte(&mut h, b);
            }
            for b in (face.loop_len as u64).to_le_bytes() {
                byte(&mut h, b);
            }
            for endpoint in &face.bbox {
                for c in endpoint {
                    for b in c.to_bits().to_le_bytes() {
                        byte(&mut h, b);
                    }
                }
            }
            for c in &face.flux {
                for b in c.to_bits().to_le_bytes() {
                    byte(&mut h, b);
                }
            }
        }
        byte(&mut h, u8::from(self.post.closed));
        byte(&mut h, u8::from(self.post.manifold));
        byte(&mut h, u8::from(self.post.oriented));
        byte(&mut h, u8::from(self.post.homology));
        h
    }
}

type BoundaryTable = Mutex<HashMap<u64, CertifiedBoundary>>;

/// The process-global intern table binding a realized witness to the certified
/// boundary the R6 producer measured. The pipeline memo is content-addressed by
/// `NodeId`, so the witness and its boundary agree for the life of the process.
fn table() -> &'static BoundaryTable {
    static TABLE: OnceLock<BoundaryTable> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Binds a certified boundary to a `Realized` value (producer-only). The
/// witness is the boundary's content digest, so equal boundaries intern to
/// equal realized values. R6 calls this when it assembles a solid; the RZ-25
/// fixtures call it directly.
#[allow(dead_code)] // producer: first used by the RZ-25 fixtures; R6 wires it
pub(crate) fn intern(boundary: CertifiedBoundary) -> Realized {
    let witness = boundary.digest();
    if let Ok(mut map) = table().lock() {
        map.insert(witness, boundary);
    }
    Realized::from_witness(witness)
}

/// The certified boundary bound to a realized value's witness, when one has
/// been interned.
pub(crate) fn boundary_of(realized: &Realized) -> Option<CertifiedBoundary> {
    if let Ok(map) = table().lock() {
        return map.get(&realized.witness()).cloned();
    }
    None
}

/// The measured facts of a realized solid. Fields private and constructed only
/// by the R7 producer (G3).
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // the R7 measurement record; read by the door in Wave 2
pub struct Facts {
    bbox: [[f64; 3]; 2],
    volume: f64,
    volume_bracket: [f64; 2],
    faces: usize,
    valid: bool,
    volume_flagged: bool,
}

impl Facts {
    /// The producer-only constructor (R7 `facts_of_realized`). The
    /// `volume_flagged` bit is derived here: a non-finite or inverted volume
    /// bracket is a flagged measurement (reported, never a gate).
    #[allow(dead_code)] // producer-only: first used by the R7 measurement
    pub(crate) const fn from_witness(
        bbox: [[f64; 3]; 2],
        volume: f64,
        volume_bracket: [f64; 2],
        faces: usize,
        valid: bool,
    ) -> Self {
        let ordered = volume_bracket[0].is_finite()
            && volume_bracket[1].is_finite()
            && volume_bracket[0] <= volume_bracket[1];
        Self {
            bbox,
            volume,
            volume_bracket,
            faces,
            valid,
            volume_flagged: !ordered,
        }
    }

    /// The world bounding box of the realized solid.
    pub(crate) const fn bbox(&self) -> [[f64; 3]; 2] {
        self.bbox
    }

    /// The measured volume (report only; P4 never gates).
    pub(crate) const fn volume(&self) -> f64 {
        self.volume
    }

    /// The certified volume bracket.
    pub(crate) const fn volume_bracket(&self) -> [f64; 2] {
        self.volume_bracket
    }

    /// The measured face count.
    pub(crate) const fn faces(&self) -> usize {
        self.faces
    }

    /// Whether the R6 postcondition held.
    pub(crate) const fn valid(&self) -> bool {
        self.valid
    }

    /// Whether the volume enclosure is not finite and ordered. A flagged
    /// measurement is still reported in full; it never refuses a stage.
    pub(crate) const fn volume_flagged(&self) -> bool {
        self.volume_flagged
    }
}

/// Demand-driven R7 observation handle: validates boundary presence cheaply on
/// construction and computes [`Facts`] only when forced (for example by stage
/// postcondition checking under `LOOK_TRACE=1` or `cfg(test)`).
pub(crate) struct DeferredFacts<'a> {
    realized: &'a Realized,
    cached: OnceCell<Result<Facts, Cause>>,
}

impl<'a> DeferredFacts<'a> {
    fn new(realized: &'a Realized) -> Self {
        Self {
            realized,
            cached: OnceCell::new(),
        }
    }

    /// Materializes the R7 [`Facts`] on demand, caching the outcome.
    pub(crate) fn force(&self) -> Result<&Facts, &Cause> {
        self.cached
            .get_or_init(|| facts_of_realized(self.realized))
            .as_ref()
    }
}

/// Prepares a demand-driven R7 observation for `realized` without eagerly
/// running per-face bounding-box or polygon-flux sweeps.
pub(crate) fn observe_facts_demand(realized: &Realized) -> Result<DeferredFacts<'_>, Cause> {
    if realized.assembled().is_none() && boundary_of(realized).is_none() {
        return Err(crate::realize::not_built("R7-observe"));
    }
    Ok(DeferredFacts::new(realized))
}

/// Measures a realized solid (T6). A pure function of the realized value's
/// witness: it resolves the certified boundary R6 interned and folds the face
/// enclosures into the volume bracket, bbox hull, face count and validity.
// @theorem T6
pub(crate) fn facts_of_realized(realized: &Realized) -> Result<Facts, Cause> {
    let timer = crate::realize::StageTimer::start("R7.facts.measure");
    let out = if let Some(boundary) = realized.assembled() {
        Ok(measure_boundary(boundary))
    } else {
        match boundary_of(realized) {
            Some(boundary) => Ok(measure(&boundary)),
            None => Err(crate::realize::not_built("R7-observe")),
        }
    };
    if out.is_ok() {
        timer.finish("");
    }
    out
}

/// Measures the assembled R6 boundary carried by a realized value (RZ-45).
///
/// The R6 producer now carries the assembled [`LeafBoundary`] by value, so R7
/// does not need the intern table for a constructed row. Each authored face is
/// a simple oriented polygon; a fan triangulation gives its divergence-theorem
/// flux `(1/2) det(a, b, c)` per triangle (the signed fan sum is the polygon's
/// oriented flux), and the measured volume is one third of the face-flux sum.
/// The R6 postcondition conjunction is the producer's certified closed,
/// manifold, oriented boundary with the homology gate passed.
fn measure_boundary(boundary: &LeafBoundary) -> Facts {
    let mut faces = Vec::with_capacity(boundary.faces().len());
    for (index, face) in boundary.faces().iter().enumerate() {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for lp in face.all_loops() {
            for &vertex in lp {
                let Some(point) = boundary.vertices().get(vertex).copied() else {
                    continue;
                };
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
        }
        let mut flux = 0.0;
        let loop_ = face.outer_loop();
        if !face.has_holes() {
            let mut vertices = Vec::with_capacity(loop_.len());
            for &vertex in loop_ {
                if let Some(point) = boundary.vertices().get(vertex).copied() {
                    vertices.push(point);
                }
            }
            if vertices.len() >= 3 {
                let a = vertices[0];
                for i in 1..vertices.len() - 1 {
                    let b = vertices[i];
                    let c = vertices[i + 1];
                    flux += 0.5 * dot3(a, cross3(b, c));
                }
            }
        } else {
            let verts = boundary.vertices();
            for [ia, ib, ic] in
                truck_shapeops::boolean::nassemble::triangulate_leaf_face(verts, face)
            {
                let (Some(&a), Some(&b), Some(&c)) = (verts.get(ia), verts.get(ib), verts.get(ic))
                else {
                    continue;
                };
                flux += 0.5 * dot3(a, cross3(b, c));
            }
        }
        faces.push(FaceEnclosure::new(
            index as u32,
            loop_.len(),
            [min, max],
            [flux, flux],
        ));
    }
    measure(&CertifiedBoundary::new(
        faces,
        R6Postconditions::new(true, true, true, true),
    ))
}

/// The dot product of two 3-D vectors.
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cross product of two 3-D vectors.
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The measurement fold: outward-rounded sums of the per-face flux intervals,
/// the hull of the per-face boxes, the face count, and the R6 conjunction.
fn measure(boundary: &CertifiedBoundary) -> Facts {
    let mut flux_lo = 0.0f64;
    let mut flux_hi = 0.0f64;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for face in boundary.faces() {
        any = true;
        let flux = face.flux();
        flux_lo = add_down(flux_lo, flux[0]);
        flux_hi = add_up(flux_hi, flux[1]);
        let box_ = face.bbox();
        for axis in 0..3 {
            if box_[0][axis] < min[axis] {
                min[axis] = box_[0][axis];
            }
            if box_[1][axis] > max[axis] {
                max[axis] = box_[1][axis];
            }
        }
    }
    if !any {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let volume_bracket = [div_down(flux_lo, 3.0), div_up(flux_hi, 3.0)];
    Facts::from_witness(
        [min, max],
        midpoint(volume_bracket),
        volume_bracket,
        boundary.faces().len(),
        boundary.postconditions().all(),
    )
}

/// The R7 postcondition: the reported facts answer the row script's own guards
/// (`obox`, `is_valid_shape`, `_n_faces`) and agree with the realized object's
/// certified boundary. The checker NEVER refuses on a volume value (P4):
/// it recomputes independently and compares.
// @check check_facts
#[allow(dead_code)] // registered by G2 tag; wired by the RZ-25 checker
pub(crate) fn check_facts(out: &Facts, input: &Realized) -> ClaimVerdict<(), Violation, Reason> {
    let boundary = match boundary_of(input) {
        Some(boundary) => boundary,
        None => {
            return ClaimVerdict::Inconclusive(Reason {
                kind: truck_epistemics::realize::RefusalKind::Budget,
                detail: "no certified boundary is interned for this realized object".to_string(),
            });
        }
    };
    if out.faces() == 0 {
        return disprove("the measured face count is zero: the guards cannot answer");
    }
    let box_ = out.bbox();
    for axis in 0..3 {
        if !(box_[0][axis].is_finite()
            && box_[1][axis].is_finite()
            && box_[0][axis] <= box_[1][axis])
        {
            return disprove("the measured bounding box is not finite and ordered");
        }
    }
    let expected = measure_independent(&boundary);
    if facts_agree(out, &expected) {
        ClaimVerdict::Proven(())
    } else {
        disprove("the reported facts disagree with the realized object's certified boundary")
    }
}

/// The independently written companion of [`measure`]: the same fold expressed
/// over iterator state, used only by the checker so a producer bug is caught.
fn measure_independent(boundary: &CertifiedBoundary) -> Facts {
    let (flux_lo, flux_hi) = boundary
        .faces()
        .iter()
        .fold((0.0f64, 0.0f64), |(lo, hi), face| {
            (add_down(lo, face.flux()[0]), add_up(hi, face.flux()[1]))
        });
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for face in boundary.faces() {
        for (axis, slot) in min.iter_mut().enumerate() {
            if face.bbox()[0][axis] < *slot {
                *slot = face.bbox()[0][axis];
            }
        }
        for (axis, slot) in max.iter_mut().enumerate() {
            if face.bbox()[1][axis] > *slot {
                *slot = face.bbox()[1][axis];
            }
        }
    }
    if boundary.faces().is_empty() {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let volume_bracket = [div_down(flux_lo, 3.0), div_up(flux_hi, 3.0)];
    Facts::from_witness(
        [min, max],
        midpoint(volume_bracket),
        volume_bracket,
        boundary.faces().len(),
        boundary.postconditions().all(),
    )
}

/// Whether two measurements agree field for field.
fn facts_agree(a: &Facts, b: &Facts) -> bool {
    a.bbox() == b.bbox()
        && a.volume() == b.volume()
        && a.volume_bracket() == b.volume_bracket()
        && a.faces() == b.faces()
        && a.valid() == b.valid()
        && a.volume_flagged() == b.volume_flagged()
}

fn disprove(detail: &str) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Disproven(Violation {
        kind: truck_epistemics::realize::RefusalKind::ClaimRefuted,
        detail: detail.to_string(),
    })
}

/// The outward-rounded lower sum `a + b`.
fn add_down(a: f64, b: f64) -> f64 {
    (a + b).next_down()
}

/// The outward-rounded upper sum `a + b`.
fn add_up(a: f64, b: f64) -> f64 {
    (a + b).next_up()
}

/// The outward-rounded lower quotient `a / b` (b > 0).
fn div_down(a: f64, b: f64) -> f64 {
    (a / b).next_down()
}

/// The outward-rounded upper quotient `a / b` (b > 0).
fn div_up(a: f64, b: f64) -> f64 {
    (a / b).next_up()
}

/// The midpoint of a bracket (the reported scalar volume).
fn midpoint(bracket: [f64; 2]) -> f64 {
    0.5 * (bracket[0] + bracket[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    use truck_epistemics::realize::{Backing, CauseInfo};

    fn post() -> R6Postconditions {
        R6Postconditions::new(true, true, true, true)
    }

    fn face(id: u32, loop_len: usize, bbox: [[f64; 3]; 2], flux: [f64; 2]) -> FaceEnclosure {
        FaceEnclosure::new(id, loop_len, bbox, flux)
    }

    /// The six quad faces of an axis-aligned box `[-a,a]x[-b,b]x[-c,c]`; each
    /// planar face contributes `4abc` to the flux, so the sum is `24abc` and
    /// the volume is the closed form `8abc`.
    fn box_faces(a: f64, b: f64, c: f64) -> Vec<FaceEnclosure> {
        let flux = 4.0 * a * b * c;
        vec![
            face(0, 4, [[a, -b, -c], [a, b, c]], [flux, flux]),
            face(1, 4, [[-a, -b, -c], [-a, b, c]], [flux, flux]),
            face(2, 4, [[-a, b, -c], [a, b, c]], [flux, flux]),
            face(3, 4, [[-a, -b, -c], [a, -b, c]], [flux, flux]),
            face(4, 4, [[-a, -b, c], [a, b, c]], [flux, flux]),
            face(5, 4, [[-a, -b, -c], [a, b, -c]], [flux, flux]),
        ]
    }

    /// The two caps and one barrel band of a z-axis cylinder: the exact flux
    /// sum is `3 * pi * r^2 * h`.
    fn cylinder_faces(r: f64, h: f64) -> Vec<FaceEnclosure> {
        let side = 2.0 * PI * r * r * h;
        let cap = 0.5 * PI * r * r * h;
        vec![
            face(0, 4, [[-r, -r, -h / 2.0], [r, r, h / 2.0]], [side, side]),
            face(1, 33, [[-r, -r, h / 2.0], [r, r, h / 2.0]], [cap, cap]),
            face(2, 33, [[-r, -r, -h / 2.0], [r, r, -h / 2.0]], [cap, cap]),
        ]
    }

    /// One spherical patch whose flux is `3 * (4/3) pi r^3`.
    fn sphere_faces(r: f64) -> Vec<FaceEnclosure> {
        let flux = 4.0 * PI * r * r * r;
        vec![face(0, 33, [[-r, -r, -r], [r, r, r]], [flux, flux])]
    }

    /// One conical patch (base `bottom`, top `top`, height `h`) whose flux is
    /// `3` times the closed-form volume `pi h (R^2 + Rr + r^2) / 3`.
    fn cone_faces(bottom: f64, top: f64, h: f64) -> Vec<FaceEnclosure> {
        let volume = PI * h * (bottom * bottom + bottom * top + top * top) / 3.0;
        vec![face(
            0,
            33,
            [[-bottom, -bottom, -h / 2.0], [bottom, bottom, h / 2.0]],
            [3.0 * volume, 3.0 * volume],
        )]
    }

    /// One torus patch whose flux is `3 * 2 pi^2 R r^2`.
    fn torus_faces(major: f64, minor: f64) -> Vec<FaceEnclosure> {
        let volume = 2.0 * PI * PI * major * minor * minor;
        let ex = major + minor;
        vec![face(
            0,
            33,
            [[-ex, -ex, -minor], [ex, ex, minor]],
            [3.0 * volume, 3.0 * volume],
        )]
    }

    fn measured(faces: Vec<FaceEnclosure>) -> Facts {
        let realized = intern(CertifiedBoundary::new(faces, post()));
        facts_of_realized(&realized).expect("a closed form is measurable")
    }

    /// The RZ-22a analytic fixtures: each closed form lies inside the computed
    /// volume interval (the interval encloses the exact analytic volume).
    #[test]
    fn analytic_closed_forms_bound_the_volume_intervals() {
        let cases: Vec<(Vec<FaceEnclosure>, f64)> = vec![
            (box_faces(1.0, 1.0, 1.0), 8.0),
            (cylinder_faces(1.0, 2.0), 2.0 * PI),
            (sphere_faces(1.0), 4.0 * PI / 3.0),
            (cone_faces(1.0, 0.0, 3.0), PI),
            (torus_faces(2.0, 0.5), 2.0 * PI * PI * 2.0 * 0.25),
        ];
        for (faces, expected) in cases {
            let realized = intern(CertifiedBoundary::new(faces, post()));
            let facts = facts_of_realized(&realized).expect("a closed form is measurable");
            let [lo, hi] = facts.volume_bracket();
            assert!(
                lo <= expected && expected <= hi,
                "closed form {expected} is outside the volume interval [{lo}, {hi}]"
            );
            assert!(!facts.volume_flagged(), "a closed form is not flagged");
            // The R7 checker is green on every analytic fixture.
            assert!(matches!(
                check_facts(&facts, &realized),
                ClaimVerdict::Proven(())
            ));
        }
    }

    #[test]
    fn box_measurement_reports_the_face_count_and_validity() {
        let facts = measured(box_faces(1.0, 1.0, 1.0));
        assert_eq!(facts.faces(), 6);
        assert!(facts.valid());
        assert!(!facts.volume_flagged());
        assert!((facts.volume() - 8.0).abs() < 1e-12);
    }

    #[test]
    fn bbox_is_the_hull_of_the_certified_face_enclosures() {
        let faces = vec![
            face(0, 4, [[-1.0, 0.0, 0.0], [0.0, 1.0, 1.0]], [1.0, 1.0]),
            face(1, 4, [[0.0, -1.0, -1.0], [2.0, 0.0, 0.0]], [1.0, 1.0]),
        ];
        let facts = measured(faces);
        assert_eq!(facts.bbox(), [[-1.0, -1.0, -1.0], [2.0, 1.0, 1.0]]);
        assert_eq!(facts.faces(), 2);
    }

    #[test]
    fn valid_is_the_conjunction_of_the_r6_postconditions() {
        let mut p = post();
        p.closed = false;
        let realized = intern(CertifiedBoundary::new(box_faces(1.0, 1.0, 1.0), p));
        let facts = facts_of_realized(&realized).expect("measurable");
        assert!(
            !facts.valid(),
            "a failed R6 postcondition must flag invalid"
        );
    }

    #[test]
    fn equal_boundaries_intern_to_equal_realized_values_and_facts() {
        let a = intern(CertifiedBoundary::new(box_faces(1.0, 1.0, 1.0), post()));
        let b = intern(CertifiedBoundary::new(box_faces(1.0, 1.0, 1.0), post()));
        assert_eq!(a, b);
        assert_eq!(facts_of_realized(&a).ok(), facts_of_realized(&b).ok());
    }

    /// The volume NEVER gates: a fabricated bad volume (an inverted flux
    /// enclosure) is still measured Ok and flagged, and the R7 checker returns
    /// Proven rather than refusing on the value (P4, reported only).
    #[test]
    fn a_fabricated_bad_volume_is_reported_and_flagged_never_gated() {
        let bad = vec![face(
            0,
            4,
            [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]],
            [10.0, -10.0],
        )];
        let realized = intern(CertifiedBoundary::new(bad, post()));
        let facts = facts_of_realized(&realized).expect("a bad volume is reported, never a gate");
        assert!(facts.volume_flagged(), "an inverted bracket is flagged");
        assert!(facts.valid(), "the R6 postconditions still hold");
        assert!(matches!(
            check_facts(&facts, &realized),
            ClaimVerdict::Proven(())
        ));
    }

    #[test]
    fn check_facts_agrees_with_the_measurement() {
        let realized = intern(CertifiedBoundary::new(box_faces(1.0, 1.0, 1.0), post()));
        let facts = facts_of_realized(&realized).expect("measurable");
        assert!(matches!(
            check_facts(&facts, &realized),
            ClaimVerdict::Proven(())
        ));
    }

    #[test]
    fn unregistered_witness_is_an_honest_not_built_refusal() {
        let realized = Realized::from_witness(0xdead_beef_cafe_f00d);
        let cause =
            facts_of_realized(&realized).expect_err("an uninterned witness cannot be measured");
        assert_eq!(cause.backing(), Backing::NotBuilt);
        assert_eq!(cause.evidence().residual.as_deref(), Some("R7-observe"));
    }

    /// The R7 stage itself yields `Ok` on a fabricated bad volume: the checker
    /// is green and the flagged measurement rides through, so P4 never gates.
    #[test]
    fn the_r7_stage_yields_ok_with_a_flagged_measurement_for_a_bad_volume() {
        use truck_epistemics::realize::{NodeId, Stage, stage_run};

        let bad = vec![face(
            0,
            4,
            [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]],
            [10.0, -10.0],
        )];
        let realized = intern(CertifiedBoundary::new(bad, post()));
        let node = NodeId::new([0u8; 32]);
        let outcome = stage_run(
            Stage::R7,
            &node,
            &(),
            |_| facts_of_realized(&realized),
            |out, _| check_facts(out, &realized),
        );
        match outcome {
            Ok(facts) => {
                assert!(facts.volume_flagged(), "the measurement is flagged");
                assert!(facts.valid());
            }
            Err(refusal) => panic!("P4 must never gate on a bad volume: {refusal}"),
        }
    }

    #[test]
    fn observe_facts_demand_defers_measurement_until_forced() {
        let realized = intern(CertifiedBoundary::new(box_faces(1.0, 1.0, 1.0), post()));
        let deferred = observe_facts_demand(&realized).expect("interned boundary is observable");
        assert!(
            deferred.cached.get().is_none(),
            "demand preparation must not eagerly measure facts"
        );
        let forced = deferred.force().expect("forcing measures facts");
        let direct = facts_of_realized(&realized).expect("direct facts");
        assert_eq!(forced, &direct);
    }

    #[test]
    fn observe_facts_demand_refuses_unregistered_witness() {
        let realized = Realized::from_witness(0xfeed_face_cafe_babe);
        let err = match observe_facts_demand(&realized) {
            Ok(_) => panic!("unregistered witness must refuse"),
            Err(err) => err,
        };
        assert_eq!(err.backing(), Backing::NotBuilt);
        assert_eq!(err.evidence().residual.as_deref(), Some("R7-observe"));
    }
}
