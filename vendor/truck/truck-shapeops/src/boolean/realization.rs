#![deny(clippy::unwrap_used)]

//! One per-incidence realization of an identity, owned by the evaluation's
//! identity table (`docs/IDENTITY_AUTHORITY_PROPOSITION.md` sections 9-11).
//!
//! A seed names one model point and may carry a stored parameter image on each
//! face it touches. Those images are placements of one point, not independent
//! points: each must be evaluated on its own face surface and charged its
//! residual to the class canonical point. This module keeps that record beside
//! the accepted parameter so consumers keep reading one authority, and keeps
//! an *observation* separate from an accepted placement: recording a nonzero
//! residual never rejects construction or authorizes a different snapped event
//! by itself.
//!
//! Every record also keeps its provenance (which producer placed it, from
//! which authored support, whether a side/trim incidence was established) and
//! an honest grade. The producer grade of a trace seed is `FloatDecided`, so a
//! numerically small residual alone never reports `Certified`.
//!
//! ```text
//! @rep(entity=Seed, form=realization_record, role=authoritative)
//! ```

use std::collections::BTreeMap;

use truck_base::cgmath64::Point3;
use truck_epistemics::P2Grade;
use truck_geometry::prelude::SearchNearestParameter;

use super::float_cover::{in_trim_polygon, point_segment_gap_uv};

/// One face of one leaf.
pub(super) type FaceKey = (usize, u32);

/// One authored edge of one leaf: `(leaf, vertex_lo, vertex_hi)`.
pub(super) type EdgeKey = (usize, usize, usize);

/// The producer that placed a realization. Kept distinct so a later consumer
/// can ask *how* a placement became accepted, not only where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RealizationSource {
    /// The seed's own stored parameter on an incident face.
    SeedIncident,
    /// The seed's stored parameter on the face across its authored edge.
    SeedPartner,
    /// The traced endpoint's marched parameter on a face with no stored seed
    /// parameter (observed, not accepted by this module).
    TraceMarched,
}

/// The validity of one placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RealizationValidity {
    /// The exact surface evaluated the parameter and the image lies within the
    /// authored trim (or on its boundary).
    Verified,
    /// The exact surface evaluated the parameter but the image lies outside
    /// the authored trim.
    OutsideTrim,
    /// No exact surface is available; the placement is retained for consumers
    /// but must not be reported as verified.
    NoSurface,
}

/// One face's realization of one identity, with its explicit residual to the
/// class canonical point. `image`/`residual` are `None` exactly when the
/// placement could not be evaluated; the parameter is still retained so a
/// migrated consumer keeps its accepted outcome.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Realization {
    /// The face parameter this face realizes the identity at.
    pub(super) uv: [f64; 2],
    /// The exact surface image of `uv`, when it could be evaluated.
    pub(super) image: Option<[f64; 3]>,
    /// `|image - class canonical|`, when the image exists.
    pub(super) residual: Option<f64>,
    /// The composed grade of the placement. A trace seed is `FloatDecided`;
    /// this module never upgrades it from a small residual.
    pub(super) grade: P2Grade,
    /// The producer that placed this realization.
    pub(super) source: RealizationSource,
    /// The authored support the producer named, when it named one.
    pub(super) support: Option<EdgeKey>,
    /// Whether the placement was checked against an established authored
    /// side/trim incidence (not merely evaluated on the surface).
    pub(super) incidence_established: bool,
    /// Revision of a mutable placement proposal; accepted records are 0.
    pub(super) revision: u32,
    /// The validity of the evaluated placement.
    pub(super) validity: RealizationValidity,
}

impl Realization {
    /// Whether the record carries an evaluated, in-trim image.
    pub(super) const fn verified(&self) -> bool {
        matches!(self.validity, RealizationValidity::Verified)
    }
}

/// The evaluation's realization records: one accepted placement per
/// `(identity, face)` and the observations a proposal path produced. The class
/// canonical point and representative stay in the identity table; a record
/// only names the point it was validated against.
#[derive(Clone, Debug, Default)]
pub(super) struct Realizations {
    accepted: BTreeMap<(u64, FaceKey), Realization>,
    observed: BTreeMap<(u64, FaceKey), Vec<Realization>>,
    unverified_accepted: usize,
    outside_trim: usize,
    rejected: usize,
}

impl Realizations {
    /// Stores one accepted placement, replacing an earlier one for the same
    /// key (revision migration); the count of unverified placements is kept.
    pub(super) fn accept(&mut self, identity: u64, face: FaceKey, record: Realization) {
        match record.validity {
            RealizationValidity::Verified => {}
            RealizationValidity::OutsideTrim => self.outside_trim += 1,
            RealizationValidity::NoSurface => {
                self.unverified_accepted += 1;
            }
        }
        self.accepted.insert((identity, face), record);
    }

    /// The accepted parameter of `identity` on `face` (the read accessor every
    /// migrated consumer uses while records replace the bare UV values).
    pub(super) fn uv(&self, identity: u64, face: FaceKey) -> Option<[f64; 2]> {
        self.accepted.get(&(identity, face)).map(|record| record.uv)
    }

    /// The full accepted record, for a consumer that must read provenance or
    /// validity rather than only the parameter.
    pub(super) fn accepted(&self, identity: u64, face: FaceKey) -> Option<&Realization> {
        self.accepted.get(&(identity, face))
    }

    /// Records an observation from a producer proposal. Observations never
    /// change an accepted placement; identical repeats at the same key are
    /// coalesced so a retraced endpoint does not duplicate accounting.
    pub(super) fn observe(&mut self, identity: u64, face: FaceKey, record: Realization) -> bool {
        let slot = self.observed.entry((identity, face)).or_default();
        if slot.contains(&record) {
            return false;
        }
        slot.push(record);
        true
    }

    /// Every observation of `identity` on `face`, in insertion order. The
    /// resolver migration reads this; until then only tests do.
    #[cfg(test)]
    pub(super) fn observations(&self, identity: u64, face: FaceKey) -> &[Realization] {
        self.observed
            .get(&(identity, face))
            .map_or(&[], Vec::as_slice)
    }

    /// The largest evaluated residual over accepted and observed placements.
    pub(super) fn max_residual(&self) -> f64 {
        self.accepted
            .values()
            .chain(self.observed.values().flatten())
            .filter_map(|record| record.residual)
            .fold(0.0f64, f64::max)
    }

    /// Accepted placements whose surface evaluation was unavailable.
    pub(super) const fn unverified_accepted(&self) -> usize {
        self.unverified_accepted
    }

    /// Accepted placements whose exact image lies outside the authored trim.
    pub(super) const fn outside_trim(&self) -> usize {
        self.outside_trim
    }

    /// Observations that could not be formed at all (non-finite input).
    pub(super) const fn rejected(&self) -> usize {
        self.rejected
    }

    /// Builds one record. Evaluates the placement on the exact surface even
    /// when it equals the previously accepted parameter: an equal value is not
    /// evidence of a valid realization. `canonical` is the class point the
    /// residual is charged to; `trim` is the authored trim polygon, when the
    /// face has one.
    pub(super) fn realize<S: truck_geometry::prelude::ParametricSurface3D>(
        &mut self,
        uv: [f64; 2],
        canonical: [f64; 3],
        surface: Option<&S>,
        trim: Option<&[[f64; 2]]>,
        source: RealizationSource,
        support: Option<EdgeKey>,
        incidence_established: bool,
    ) -> Option<Realization> {
        if !uv.iter().all(|value| value.is_finite())
            || !canonical.iter().all(|value| value.is_finite())
        {
            self.rejected += 1;
            return None;
        }
        let (image, residual, validity) = match surface {
            Some(surface) => {
                let Some((image, residual)) = evaluate(surface, uv, canonical) else {
                    self.rejected += 1;
                    return None;
                };
                let inside = trim.is_none_or(|polygon| {
                    polygon.len() < 3
                        || in_trim_polygon(uv, polygon)
                        || (0..polygon.len()).any(|index| {
                            point_segment_gap_uv(
                                uv,
                                polygon[index],
                                polygon[(index + 1) % polygon.len()],
                            ) <= 1.0e-9
                        })
                });
                let validity = if inside {
                    RealizationValidity::Verified
                } else {
                    RealizationValidity::OutsideTrim
                };
                (Some(image), Some(residual), validity)
            }
            None => (None, None, RealizationValidity::NoSurface),
        };
        Some(Realization {
            uv,
            image,
            residual,
            grade: P2Grade::FloatDecided,
            source,
            support,
            incidence_established,
            revision: 0,
            validity,
        })
    }
}

/// The exact projection result of one face placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ProjectedUv {
    /// The projected and boundary-snapped parameter.
    pub(super) uv: [f64; 2],
    /// The exact surface image.
    pub(super) image: [f64; 3],
    /// `|image - query|`.
    pub(super) residual: f64,
}

/// Why one face could not realize a model point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ProjectionRejection {
    /// The nearest-parameter solve returned nothing.
    Projection,
    /// The solver or the surface produced a non-finite value.
    NonFinite,
    /// The surface image is farther than the caller's tolerance from the
    /// point (the model-space gap, not the parameter distance).
    OffPoint { residual: f64 },
    /// The point projects outside the authored trim (and not on its boundary).
    OutsideTrim,
}

/// Moves a parameter within rounding of a square side onto the side.
pub(super) fn snap01(value: f64) -> f64 {
    if value.abs() <= 1.0e-9 {
        0.0
    } else if (value - 1.0).abs() <= 1.0e-9 {
        1.0
    } else {
        value
    }
}

/// The shared finite/projection/trim realization used by every consumer that
/// must place one model point on one face: a nearest-parameter solve from a
/// supplied hint, finite checks, the model-space residual to `point`, and
/// authored trim membership (interior or boundary). The identity authority and
/// the overlay resolver call this one implementation.
pub(super) fn project_and_validate<S>(
    surface: &S,
    trim: &[[f64; 2]],
    point: [f64; 3],
    hint: [f64; 2],
    tolerance: f64,
) -> Result<ProjectedUv, ProjectionRejection>
where
    S: truck_geometry::prelude::ParametricSurface3D
        + SearchNearestParameter<truck_geometry::prelude::D2, Point = Point3>,
{
    if !point.iter().all(|value| value.is_finite())
        || !hint.iter().all(|value| value.is_finite())
        || !tolerance.is_finite()
        || tolerance <= 0.0
    {
        return Err(ProjectionRejection::NonFinite);
    }
    let query = Point3::new(point[0], point[1], point[2]);
    let Some((u, v)) = surface.search_nearest_parameter(query, Some(hint.into()), 20) else {
        return Err(ProjectionRejection::Projection);
    };
    let uv = [snap01(u), snap01(v)];
    if !uv.iter().all(|value| value.is_finite()) {
        return Err(ProjectionRejection::NonFinite);
    }
    let image = surface.subs(uv[0], uv[1]);
    if !image.x.is_finite() || !image.y.is_finite() || !image.z.is_finite() {
        return Err(ProjectionRejection::NonFinite);
    }
    let residual = (image.x - point[0])
        .hypot(image.y - point[1])
        .hypot(image.z - point[2]);
    if !residual.is_finite() {
        return Err(ProjectionRejection::NonFinite);
    }
    if residual > tolerance {
        return Err(ProjectionRejection::OffPoint { residual });
    }
    if trim.len() < 3 {
        return Err(ProjectionRejection::OutsideTrim);
    }
    let on_boundary = (0..trim.len()).any(|index| {
        point_segment_gap_uv(uv, trim[index], trim[(index + 1) % trim.len()]) <= 1.0e-9
    });
    if !in_trim_polygon(uv, trim) && !on_boundary {
        return Err(ProjectionRejection::OutsideTrim);
    }
    Ok(ProjectedUv {
        uv,
        image: [image.x, image.y, image.z],
        residual,
    })
}

/// The common point of three surfaces: Newton on the square system
/// `S0(u0,v0) = S1(u1,v1) = S2(u2,v2)` (six equations, six unknowns) from
/// the three faces' own estimates. Returns each face's parameter and the
/// common point when the three images agree to `1e-9` relative to the
/// coordinates' magnitude (a transverse triple point converges
/// quadratically). `None` when a step is singular (two of the surfaces are
/// tangent there), a value is non-finite, or the solve does not converge;
/// the caller keeps its estimate. FloatDecided: the solve does not certify.
pub(super) fn solve_triple_point<S: truck_geometry::prelude::ParametricSurface3D>(
    surfaces: [&S; 3],
    start: [[f64; 2]; 3],
) -> Option<([[f64; 2]; 3], [f64; 3])> {
    let mut x = [
        start[0][0],
        start[0][1],
        start[1][0],
        start[1][1],
        start[2][0],
        start[2][1],
    ];
    if !x.iter().all(|value| value.is_finite()) {
        return None;
    }
    let point = |index: usize, x: &[f64; 6]| surfaces[index].subs(x[2 * index], x[2 * index + 1]);
    for _ in 0..30 {
        let (p0, p1, p2) = (point(0, &x), point(1, &x), point(2, &x));
        let scale = 1.0f64.max(p0.x.abs()).max(p0.y.abs()).max(p0.z.abs());
        let r = [
            p0.x - p1.x,
            p0.y - p1.y,
            p0.z - p1.z,
            p0.x - p2.x,
            p0.y - p2.y,
            p0.z - p2.z,
        ];
        if !r.iter().all(|value| value.is_finite()) {
            return None;
        }
        let norm = r.iter().map(|value| value * value).sum::<f64>().sqrt();
        if norm <= 1.0e-12 * scale {
            let mean = [
                (p0.x + p1.x + p2.x) / 3.0,
                (p0.y + p1.y + p2.y) / 3.0,
                (p0.z + p1.z + p2.z) / 3.0,
            ];
            return Some(([[x[0], x[1]], [x[2], x[3]], [x[4], x[5]]], mean));
        }
        let d = |index: usize, x: &[f64; 6]| {
            (
                surfaces[index].uder(x[2 * index], x[2 * index + 1]),
                surfaces[index].vder(x[2 * index], x[2 * index + 1]),
            )
        };
        let ((a_u, a_v), (b_u, b_v), (c_u, c_v)) = (d(0, &x), d(1, &x), d(2, &x));
        // Rows 0..3: S0 - S1; rows 3..6: S0 - S2. Columns: u0 v0 u1 v1 u2 v2.
        let mut m = [[0.0f64; 7]; 6];
        for axis in 0..3 {
            m[axis] = [
                a_u[axis], a_v[axis], -b_u[axis], -b_v[axis], 0.0, 0.0, -r[axis],
            ];
            m[axis + 3] = [
                a_u[axis],
                a_v[axis],
                0.0,
                0.0,
                -c_u[axis],
                -c_v[axis],
                -r[axis + 3],
            ];
        }
        let step = gauss_solve6(m)?;
        for (value, delta) in x.iter_mut().zip(step) {
            *value += delta;
        }
        if !x.iter().all(|value| value.is_finite()) {
            return None;
        }
    }
    None
}

/// Gaussian elimination with partial pivoting on one augmented 6x7 system.
/// `None` when a pivot vanishes relative to the matrix scale (singular).
fn gauss_solve6(mut m: [[f64; 7]; 6]) -> Option<[f64; 6]> {
    let scale = m
        .iter()
        .flat_map(|row| row[..6].iter())
        .fold(0.0f64, |best, value| best.max(value.abs()));
    if !(scale > 0.0) {
        return None;
    }
    for column in 0..6 {
        let pivot =
            (column..6).max_by(|&a, &b| m[a][column].abs().total_cmp(&m[b][column].abs()))?;
        if m[pivot][column].abs() <= 1.0e-12 * scale {
            return None;
        }
        m.swap(column, pivot);
        for row in column + 1..6 {
            let factor = m[row][column] / m[column][column];
            for k in column..7 {
                m[row][k] -= factor * m[column][k];
            }
        }
    }
    let mut x = [0.0f64; 6];
    for row in (0..6).rev() {
        let mut value = m[row][6];
        for k in row + 1..6 {
            value -= m[row][k] * x[k];
        }
        x[row] = value / m[row][row];
    }
    x.iter().all(|value| value.is_finite()).then_some(x)
}

/// Evaluates one face parameter and returns its exact image and residual to
/// the class canonical point. Used for observations and tests; a non-finite
/// input never passes.
pub(super) fn evaluate<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv: [f64; 2],
    canonical: [f64; 3],
) -> Option<([f64; 3], f64)> {
    if !uv.iter().all(|value| value.is_finite()) || !canonical.iter().all(|value| value.is_finite())
    {
        return None;
    }
    let image = surface.subs(uv[0], uv[1]);
    if !image.x.is_finite() || !image.y.is_finite() || !image.z.is_finite() {
        return None;
    }
    let point = [image.x, image.y, image.z];
    let residual = (point[0] - canonical[0])
        .hypot(point[1] - canonical[1])
        .hypot(point[2] - canonical[2]);
    residual.is_finite().then_some((point, residual))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test fixtures: a failed expectation or an out-of-range index is the test failure"
)]
mod tests {
    use serde_json::Value;

    use super::*;
    use truck_base::cgmath64::{Point3, Vector4};
    use truck_geometry::prelude::{NurbsSurface, SearchNearestParameter};

    use crate::boolean::float_cover::{net_surface, quad_surface_from_corners};
    use crate::boolean::float_trace::clamp_overshoot;
    use crate::boolean::nary::RationalNet;

    fn fixture() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/m017_realization_triangle.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).expect("the m017 realization fixture is JSON")
    }

    fn uv(value: &Value) -> [f64; 2] {
        [
            value[0].as_f64().expect("fixture u"),
            value[1].as_f64().expect("fixture v"),
        ]
    }

    fn point(value: &Value) -> [f64; 3] {
        [
            value[0].as_f64().expect("fixture x"),
            value[1].as_f64().expect("fixture y"),
            value[2].as_f64().expect("fixture z"),
        ]
    }

    fn face<'a>(fixture: &'a Value, leaf: usize, index: u32) -> &'a Value {
        fixture["faces"]
            .as_array()
            .expect("fixture faces")
            .iter()
            .find(|face| {
                face["leaf"].as_u64() == Some(leaf as u64)
                    && face["face"].as_u64() == Some(index as u64)
            })
            .unwrap_or_else(|| panic!("fixture carries face {leaf}:{index}"))
    }

    fn surface(face: &Value) -> NurbsSurface<Vector4> {
        if let Some(net) = face.get("net") {
            let net_value = |key: &str| net[key].as_array().expect("fixture net array");
            let knots_u: Vec<f64> = net_value("knots_u")
                .iter()
                .map(|value| value.as_f64().expect("knot"))
                .collect();
            let knots_v: Vec<f64> = net_value("knots_v")
                .iter()
                .map(|value| value.as_f64().expect("knot"))
                .collect();
            let points: Vec<[f64; 3]> = net_value("points").iter().map(point).collect();
            let weights: Vec<f64> = net_value("weights")
                .iter()
                .map(|value| value.as_f64().expect("weight"))
                .collect();
            let net = RationalNet::from_parts(
                net["degree_u"].as_u64().expect("degree u") as usize,
                net["degree_v"].as_u64().expect("degree v") as usize,
                knots_u,
                knots_v,
                points,
                weights,
                face["trim"]
                    .as_array()
                    .expect("trim")
                    .iter()
                    .map(uv)
                    .collect(),
            )
            .expect("the fixture net admits");
            net_surface(&net).expect("the fixture net converts")
        } else {
            let quad = face["quad"].as_array().expect("fixture quad");
            quad_surface_from_corners([
                point(&quad[0]),
                point(&quad[1]),
                point(&quad[2]),
                point(&quad[3]),
            ])
        }
    }

    fn trim(face: &Value) -> Vec<[f64; 2]> {
        face["trim"]
            .as_array()
            .expect("trim")
            .iter()
            .map(uv)
            .collect()
    }

    fn measured_seed(fixture: &Value) -> (Value, [f64; 3]) {
        let key = fixture["measured"]["seed_key"].clone();
        let seed = fixture["seeds"]
            .as_array()
            .expect("fixture seeds")
            .iter()
            .find(|seed| seed["id"] == key)
            .expect("the measured seed is present");
        (seed.clone(), point(&seed["model"]))
    }

    fn assert_close(actual: f64, expected: f64, relative: f64, what: &str) {
        let scale = expected.abs().max(1.0);
        assert!(
            (actual - expected).abs() <= relative * scale,
            "{what}: got {actual:?}, expected {expected:?} (+-{relative} relative)"
        );
    }

    /// The measured m017 triangle replays on its exact admitted surfaces: the
    /// seed has no stored parameter on 21:7, the traced parameter there is
    /// 0.007322050629567188 from the seed's canonical point, the seed's own
    /// 21:39 placement has zero residual, and the dangling-edge snap to
    /// 21:39's v=0 side leaves 0.006088062597956665. Both are reproducible
    /// local placements, not rounding-accurate ones.
    #[test]
    fn m017_measured_triangle_reproduces_on_its_exact_surfaces() {
        let fixture = fixture();
        let measured = &fixture["measured"];
        let (seed, canonical) = measured_seed(&fixture);
        let face_21_7 = face(&fixture, 21, 7);
        let face_21_39 = face(&fixture, 21, 39);
        let face_23_28 = face(&fixture, 23, 28);
        let surface_21_7 = surface(face_21_7);
        let surface_21_39 = surface(face_21_39);
        let surface_23_28 = surface(face_23_28);
        assert_close(canonical[0], -3640.426052075025, 1.0e-15, "seed x");
        assert_close(canonical[2], 311.4501599703733, 1.0e-15, "seed z");

        // The measured seed is recorded on 23:28, 23:60 and its other face
        // 21:39; it has no stored parameter on 21:7.
        let stored_on = |leaf: u64, index: u64| {
            seed["uv_incident"]
                .as_array()
                .expect("incidents")
                .iter()
                .any(|incident| {
                    incident[0][0].as_u64() == Some(leaf) && incident[0][1].as_u64() == Some(index)
                })
        };
        assert!(!stored_on(21, 7), "the seed must have no 21:7 incidence");
        assert!(stored_on(23, 28), "the seed is incident to 23:28");
        let incident_23_28 = seed["uv_incident"]
            .as_array()
            .expect("incidents")
            .iter()
            .find(|incident| {
                incident[0][0].as_u64() == Some(23) && incident[0][1].as_u64() == Some(28)
            })
            .map(|incident| uv(&incident[1]))
            .expect("the 23:28 copy");
        assert_close(incident_23_28[0], 2.0 / 3.0, 1.0e-15, "seed 23:28 u");
        assert_eq!(incident_23_28[1], 1.0);
        let (seed_21_39_image, seed_21_39_residual) =
            evaluate(&surface_21_39, uv(&measured["seed_21_39_uv"]), canonical)
                .expect("the seed's own 21:39 placement evaluates");
        assert_close(
            seed_21_39_residual,
            measured["seed_21_39_residual"]
                .as_f64()
                .expect("measured residual"),
            1.0e-12,
            "seed 21:39 residual",
        );
        assert_close(seed_21_39_image[0], canonical[0], 1.0e-12, "seed 21:39 x");

        // The traced 21:7 endpoint keeps the march parameter (the seed has no
        // stored parameter there) and its image carries the full model gap.
        let (trace_image, trace_residual) =
            evaluate(&surface_21_7, uv(&measured["trace_21_7_raw_uv"]), canonical)
                .expect("the traced 21:7 endpoint evaluates");
        for axis in 0..3 {
            assert_close(
                trace_image[axis],
                point(&measured["trace_21_7_image"])[axis],
                1.0e-12,
                "traced 21:7 image",
            );
        }
        assert_close(
            trace_residual,
            measured["trace_21_7_residual"]
                .as_f64()
                .expect("measured residual"),
            1.0e-12,
            "traced 21:7 residual",
        );

        // The same seed point realized exactly on its partner face.
        let (partner_image, partner_residual) =
            evaluate(&surface_23_28, [2.0 / 3.0, 1.0], canonical)
                .expect("the partner placement evaluates");
        assert_close(partner_residual, 0.0, 1.0e-12, "partner residual");
        assert_close(partner_image[2], canonical[2], 1.0e-12, "partner z");

        // The measured dangling-edge snap: moving v to the authored side
        // leaves the canonical model position untouched, so the residual
        // becomes the second independent placement gap.
        let (_, snap_residual) =
            evaluate(&surface_21_39, uv(&measured["snap_21_39_uv"]), canonical)
                .expect("the snapped 21:39 placement evaluates");
        assert_close(
            snap_residual,
            measured["snap_21_39_residual"]
                .as_f64()
                .expect("measured residual"),
            1.0e-12,
            "snapped 21:39 residual",
        );

        // The mirror exit's stay point is the UNCLAMPED [u, 1.000000001];
        // the decision checks the clamped parameter. The clamped point lies on
        // the seed's authored edge (23, 59, 61) in 23:28's own chart; the raw
        // point does not.
        let raw_stay = uv(&measured["stay_uv_raw"]);
        let clamped = [clamp_overshoot(raw_stay[0]), clamp_overshoot(raw_stay[1])];
        let expected_clamped = uv(&measured["stay_uv_clamped"]);
        assert_eq!(clamped[0].to_bits(), expected_clamped[0].to_bits());
        assert_eq!(clamped[1].to_bits(), expected_clamped[1].to_bits());
        let loop_23_28 = face_23_28["loop"].as_array().expect("loop");
        let segment = |lo: u64, hi: u64| -> ([f64; 2], [f64; 2]) {
            let count = loop_23_28.len();
            (0..count)
                .find_map(|index| {
                    let a = loop_23_28[index]["vertex"].as_u64()?;
                    let b = loop_23_28[(index + 1) % count]["vertex"].as_u64()?;
                    ((a == lo && b == hi) || (a == hi && b == lo)).then_some((
                        uv(&loop_23_28[index]["uv"]),
                        uv(&loop_23_28[(index + 1) % count]["uv"]),
                    ))
                })
                .unwrap_or_else(|| panic!("the 23:28 loop carries edge {lo}-{hi}"))
        };
        let (edge_61, edge_59) = segment(61, 59);
        assert!(
            point_segment_gap_uv(raw_stay, edge_61, edge_59) > 1.0e-9,
            "the unclamped stay parameter is not on the authored edge"
        );
        assert!(
            point_segment_gap_uv(clamped, edge_61, edge_59) <= 1.0e-9,
            "the clamped stay parameter is on the authored edge"
        );
    }

    /// A local projection from the 21:7 hint reproduces the second measured
    /// placement, while the partner face projects the same canonical point
    /// exactly. Both are graded by the residual, not by identity alone.
    #[test]
    fn m017_local_projection_reproduces_both_face_realizations() {
        let fixture = fixture();
        let measured = &fixture["measured"];
        let (_, canonical) = measured_seed(&fixture);
        let face_21_7 = face(&fixture, 21, 7);
        let face_23_28 = face(&fixture, 23, 28);
        let surface_21_7 = surface(face_21_7);
        let surface_23_28 = surface(face_23_28);
        let hint = uv(&measured["trace_21_7_raw_uv"]);
        // The raw nearest-parameter solve reproduces the recorded local
        // placement, but it is not a rounding-accurate realization: the
        // resolver refuses it at its 1e-6 band instead of widening the band.
        let (solved, solved_residual) = surface_21_7
            .search_nearest_parameter(
                Point3::new(canonical[0], canonical[1], canonical[2]),
                Some(hint.into()),
                20,
            )
            .map(|(u, v)| {
                let uv = [u, v];
                let (_, residual) =
                    evaluate(&surface_21_7, uv, canonical).expect("the solve evaluates");
                (uv, residual)
            })
            .expect("a local nearest-parameter solution exists");
        let expected = uv(&measured["projection_21_7_uv"]);
        for axis in 0..2 {
            assert_close(
                solved[axis],
                expected[axis],
                1.0e-9,
                "projected 21:7 parameter",
            );
        }
        assert_close(
            solved_residual,
            measured["projection_21_7_residual"]
                .as_f64()
                .expect("measured projection residual"),
            1.0e-12,
            "projected 21:7 residual",
        );
        assert!(matches!(
            project_and_validate(
                &surface_21_7,
                &trim(face_21_7),
                canonical,
                hint,
                1.0e-6,
            ),
            Err(ProjectionRejection::OffPoint { residual })
                if (residual - solved_residual).abs() <= 1.0e-12
        ));
        let partner = project_and_validate(
            &surface_23_28,
            &trim(face_23_28),
            canonical,
            uv(&measured["stay_uv_clamped"]),
            1.0e-6,
        )
        .expect("the partner projection is exact");
        let expected_partner = uv(&measured["projection_23_28_uv"]);
        for axis in 0..2 {
            assert_close(
                partner.uv[axis],
                expected_partner[axis],
                1.0e-9,
                "projected 23:28 parameter",
            );
        }
        assert_close(
            partner.residual,
            measured["projection_23_28_residual"]
                .as_f64()
                .expect("measured partner residual"),
            1.0e-12,
            "projected 23:28 residual",
        );
    }

    /// The m017 triangle's true event is the crossing of the two prisms' cap
    /// edges in the shared cap plane y = 86: edge 23:(59,61) (23:28's v = 1
    /// side) meets edge 21:(17,19) (21:7's v = 1 side) at X, computed here in
    /// exact rationals from the authored quads. Each edge lies flat in the
    /// other leaf's coplanar cap over a run, and the run ends at X. The root
    /// finder must place each run end at X to rounding, not at the last
    /// sample (tau = 22/33 put the seed 7.3e-3 mm off X), and must not drop
    /// it. "To rounding" is the run predicate's own: it takes a parameter
    /// within 1e-9 past the trim side as on it, which leaves ~1e-8 mm, inside
    /// the S9a 1e-6 mm coincidence band; the band asserted is 1e-7 mm.
    #[test]
    fn m017_coplanar_cap_run_ends_land_on_the_edge_edge_event() {
        use crate::boolean::float_trace::edge_face_roots;
        let fixture = fixture();
        let face_21_7 = face(&fixture, 21, 7);
        let face_21_39 = face(&fixture, 21, 39);
        let face_23_28 = face(&fixture, 23, 28);
        let face_23_60 = face(&fixture, 23, 60);
        // X from the authored profile lines (x, z) of the two walls (both
        // walls are extrusions along y; the caps lie in y = 86). The f64
        // solve agrees with an exact rational solve to 1e-13 mm.
        let quad = |face: &Value, index: usize| point(&face["quad"][index]);
        let (a0, a1) = (quad(face_21_7, 0), quad(face_21_7, 1));
        let (b0, b1) = (quad(face_23_28, 0), quad(face_23_28, 1));
        let (dx, dz) = (a1[0] - a0[0], a1[2] - a0[2]);
        let (ex, ez) = (b1[0] - b0[0], b1[2] - b0[2]);
        let det = dx * ez - dz * ex;
        let t = ((b0[0] - a0[0]) * ez - (b0[2] - a0[2]) * ex) / det;
        let s = ((b0[0] - a0[0]) * dz - (b0[2] - a0[2]) * dx) / det;
        let x = [a0[0] + t * dx, 86.0, a0[2] + t * dz];
        let cases = [
            (face_23_28, face_21_39, s, "edge 23:(59,61) in cap 21:39"),
            (face_21_7, face_23_60, t, "edge 21:(17,19) in cap 23:60"),
        ];
        for (edge_face, cap, expected_tau, what) in cases {
            let edge_surface = surface(edge_face);
            let cap_surface = surface(cap);
            let cap_trim = trim(cap);
            let roots = edge_face_roots(
                &edge_surface,
                [0.0, 1.0],
                [1.0, 1.0],
                &cap_surface,
                |uv| in_trim_polygon(uv, &cap_trim),
                |point| {
                    cap_surface
                        .search_nearest_parameter(point, None, 20)
                        .map(Into::into)
                },
                0.1,
            );
            let at_x = roots.iter().find(|root| {
                (root.2[0] - x[0])
                    .hypot(root.2[1] - x[1])
                    .hypot(root.2[2] - x[2])
                    <= 1.0e-7
            });
            let Some(root) = at_x else {
                panic!("{what}: no root at X {x:?}; roots {roots:?}");
            };
            assert_close(root.0, expected_tau, 1.0e-7, what);
            // No root sits at a sample of the run near X instead.
            assert!(
                roots
                    .iter()
                    .all(|other| other == root
                        || (other.2[0] - x[0]).hypot(other.2[2] - x[2]) > 1.0e-2),
                "{what}: a sample-grid run end survives beside X: {roots:?}"
            );
        }
    }

    /// Observations stay separate from accepted placements; equal UV values
    /// do not bypass evaluation, and non-finite input is never verified.
    #[test]
    fn observations_do_not_accept_and_equal_uv_still_evaluates() {
        let fixture = fixture();
        let (_, canonical) = measured_seed(&fixture);
        let face_21_7 = face(&fixture, 21, 7);
        let surface_21_7 = surface(face_21_7);
        let mut records = Realizations::default();
        let raw = uv(&fixture["measured"]["trace_21_7_raw_uv"]);
        let record = records
            .realize(
                raw,
                canonical,
                Some(&surface_21_7),
                Some(&trim(face_21_7)),
                RealizationSource::TraceMarched,
                Some((23, 59, 61)),
                false,
            )
            .expect("the observed placement evaluates");
        assert_eq!(record.grade, P2Grade::FloatDecided);
        assert_eq!(record.validity, RealizationValidity::Verified);
        assert_close(
            record.residual.expect("observed residual"),
            fixture["measured"]["trace_21_7_residual"]
                .as_f64()
                .expect("measured residual"),
            1.0e-12,
            "observed residual",
        );
        assert!(records.observe(0x14b6, (21, 7), record.clone()));
        assert!(!records.observe(0x14b6, (21, 7), record.clone()));
        assert_eq!(records.uv(0x14b6, (21, 7)), None);
        assert_eq!(records.observations(0x14b6, (21, 7)).len(), 1);
        assert!(records.max_residual() > 7.0e-3);

        // The accepted placement repeats the same UV: the record still
        // evaluates it and charges the residual.
        records.accept(0x14b6, (21, 7), record.clone());
        let accepted = records.accepted(0x14b6, (21, 7)).expect("accepted");
        assert_eq!(accepted.uv, raw);
        assert!(accepted.residual.is_some_and(|residual| residual > 7.0e-3));
        assert_eq!(records.uv(0x14b6, (21, 7)), Some(raw));

        // Non-finite input is rejected, not stored as an unverified success.
        assert!(records
            .realize(
                [f64::NAN, raw[1]],
                canonical,
                Some(&surface_21_7),
                None,
                RealizationSource::TraceMarched,
                None,
                false,
            )
            .is_none());
        assert_eq!(records.rejected(), 1);
        assert!(evaluate(&surface_21_7, [f64::INFINITY, raw[1]], canonical).is_none());
    }

    /// Three transverse planes meet at one point: the solve finds it from
    /// perturbed starts and places each face exactly there. Two parallel
    /// planes have no common point: the step is singular and the solve
    /// reports nothing instead of inventing one.
    #[test]
    fn triple_point_solve_meets_three_surfaces_or_refuses() {
        // x = 1, y = 2, z = 3, each a unit quad spanning [0, 4] in its plane.
        let x_plane = quad_surface_from_corners([
            [1.0, 0.0, 0.0],
            [1.0, 4.0, 0.0],
            [1.0, 4.0, 4.0],
            [1.0, 0.0, 4.0],
        ]);
        let y_plane = quad_surface_from_corners([
            [0.0, 2.0, 0.0],
            [4.0, 2.0, 0.0],
            [4.0, 2.0, 4.0],
            [0.0, 2.0, 4.0],
        ]);
        let z_plane = quad_surface_from_corners([
            [0.0, 0.0, 3.0],
            [4.0, 0.0, 3.0],
            [4.0, 4.0, 3.0],
            [0.0, 4.0, 3.0],
        ]);
        let (uvs, point) = solve_triple_point(
            [&x_plane, &y_plane, &z_plane],
            [[0.4, 0.8], [0.3, 0.7], [0.2, 0.6]],
        )
        .expect("three transverse planes meet");
        for (axis, expected) in [1.0, 2.0, 3.0].iter().enumerate() {
            assert!((point[axis] - expected).abs() <= 1.0e-12, "point {point:?}");
        }
        for (surface, uv) in [&x_plane, &y_plane, &z_plane].iter().zip(uvs) {
            let (_, residual) = evaluate(surface, uv, point).expect("evaluates");
            assert!(residual <= 1.0e-12, "a face misses the point by {residual}");
        }
        let parallel = quad_surface_from_corners([
            [1.5, 0.0, 0.0],
            [1.5, 4.0, 0.0],
            [1.5, 4.0, 4.0],
            [1.5, 0.0, 4.0],
        ]);
        assert!(solve_triple_point(
            [&x_plane, &parallel, &z_plane],
            [[0.4, 0.8], [0.3, 0.7], [0.2, 0.6]],
        )
        .is_none());
    }

    /// A projection that leaves the authored trim, or whose image is farther
    /// than the tolerance, is a structured refusal, not a success.
    #[test]
    fn projection_refuses_outside_trim_and_off_point() {
        let fixture = fixture();
        let (_, canonical) = measured_seed(&fixture);
        let face_21_7 = face(&fixture, 21, 7);
        let surface_21_7 = surface(face_21_7);
        let trim_21_7 = trim(face_21_7);
        let far = [canonical[0] + 1.0, canonical[1], canonical[2]];
        assert!(matches!(
            project_and_validate(
                &surface_21_7,
                &trim_21_7,
                far,
                uv(&fixture["measured"]["trace_21_7_raw_uv"]),
                1.0e-6
            ),
            Err(ProjectionRejection::OffPoint { .. })
        ));
        assert!(matches!(
            project_and_validate(
                &surface_21_7,
                &trim_21_7,
                canonical,
                [f64::NAN, 0.5],
                1.0e-6
            ),
            Err(ProjectionRejection::NonFinite)
        ));
        // The face's trim is the unit square in its own chart; a point whose
        // projection lies far inside the parameter domain but outside the
        // authored polygon is refused by the trim test.
        let narrow = [[0.0, 0.0], [0.2, 0.0], [0.2, 0.2], [0.0, 0.2]];
        let face_23_28 = face(&fixture, 23, 28);
        let surface_23_28 = surface(face_23_28);
        let projected = project_and_validate(
            &surface_23_28,
            &narrow,
            canonical,
            uv(&fixture["measured"]["stay_uv_clamped"]),
            1.0e-6,
        );
        assert!(matches!(projected, Err(ProjectionRejection::OutsideTrim)));
    }
}
