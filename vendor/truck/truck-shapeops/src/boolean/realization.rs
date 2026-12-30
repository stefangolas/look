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

use truck_epistemics::P2Grade;

use super::float_cover::{in_trim_polygon, point_segment_gap_uv};

/// One face of one leaf.
pub(super) type FaceKey = (usize, u32);

/// One authored edge of one leaf: `(leaf, vertex_lo, vertex_hi)`.
pub(super) type EdgeKey = (usize, usize, usize);

/// Provenance metadata recorded alongside a [`Realization`].
#[derive(Clone, Copy, Debug)]
pub(super) struct RealizationMeta {
    pub(super) source: RealizationSource,
    pub(super) support: Option<EdgeKey>,
    pub(super) incidence_established: bool,
}

impl RealizationMeta {
    pub(super) const fn new(
        source: RealizationSource,
        support: Option<EdgeKey>,
        incidence_established: bool,
    ) -> Self {
        Self {
            source,
            support,
            incidence_established,
        }
    }
}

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
        meta: RealizationMeta,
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
                const UV_BORDER_TOL: f64 = 1.0e-9; // H-3
                let inside = trim.is_none_or(|polygon| {
                    polygon.len() < 3
                        || in_trim_polygon(uv, polygon)
                        || polygon
                            .iter()
                            .zip(polygon.iter().cycle().skip(1))
                            .any(|(&a, &b)| point_segment_gap_uv(uv, a, b) <= UV_BORDER_TOL)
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
            source: meta.source,
            support: meta.support,
            incidence_established: meta.incidence_established,
            revision: 0,
            validity,
        })
    }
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
    let [s0, s1, s2] = surfaces;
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
    for _ in 0..30 {
        let [u0, v0, u1, v1, u2, v2] = x;
        let (p0, p1, p2) = (s0.subs(u0, v0), s1.subs(u1, v1), s2.subs(u2, v2));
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
            return Some(([[u0, v0], [u1, v1], [u2, v2]], mean));
        }
        let (a_u, a_v) = (s0.uder(u0, v0), s0.vder(u0, v0));
        let (b_u, b_v) = (s1.uder(u1, v1), s1.vder(u1, v1));
        let (c_u, c_v) = (s2.uder(u2, v2), s2.vder(u2, v2));
        // Rows 0..3: S0 - S1; rows 3..6: S0 - S2. Columns: u0 v0 u1 v1 u2 v2.
        let [r0, r1, r2, r3, r4, r5] = r;
        let m = [
            [a_u.x, a_v.x, -b_u.x, -b_v.x, 0.0, 0.0, -r0],
            [a_u.y, a_v.y, -b_u.y, -b_v.y, 0.0, 0.0, -r1],
            [a_u.z, a_v.z, -b_u.z, -b_v.z, 0.0, 0.0, -r2],
            [a_u.x, a_v.x, 0.0, 0.0, -c_u.x, -c_v.x, -r3],
            [a_u.y, a_v.y, 0.0, 0.0, -c_u.y, -c_v.y, -r4],
            [a_u.z, a_v.z, 0.0, 0.0, -c_u.z, -c_v.z, -r5],
        ];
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
        .flat_map(|row| row.iter().take(6))
        .fold(0.0f64, |best, value| best.max(value.abs()));
    if scale.is_nan() || scale <= 0.0 {
        return None;
    }
    for column in 0..6 {
        let (rel_pivot, _) = m
            .get(column..)?
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                a.get(column)
                    .map_or(0.0, |v| v.abs())
                    .total_cmp(&b.get(column).map_or(0.0, |v| v.abs()))
            })?;
        let pivot = column + rel_pivot;
        const PIVOT_SCALE_TOL: f64 = 1.0e-12; // H-3
        if m.get(pivot).and_then(|row| row.get(column))?.abs() <= PIVOT_SCALE_TOL * scale {
            return None;
        }
        m.swap(column, pivot);
        let (head, rest) = m.split_at_mut(column + 1);
        let pivot_row = head.last()?;
        let diag = *pivot_row.get(column)?;
        for row in rest {
            let factor = *row.get(column)? / diag;
            for (slot, &pv) in row
                .get_mut(column..)?
                .iter_mut()
                .zip(pivot_row.get(column..)?.iter())
            {
                *slot -= factor * pv;
            }
        }
    }
    let mut x = [0.0f64; 6];
    for row_idx in (0..6).rev() {
        let row = m.get(row_idx)?;
        let mut value = *row.get(6)?;
        for (&coeff, &xk) in row
            .get(row_idx + 1..6)?
            .iter()
            .zip(x.get(row_idx + 1..)?.iter())
        {
            value -= coeff * xk;
        }
        *x.get_mut(row_idx)? = value / *row.get(row_idx)?;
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
mod tests {
    use serde_json::Value;

    use super::*;
    use truck_base::cgmath64::Vector4;
    use truck_geometry::prelude::{NurbsSurface, SearchNearestParameter};

    use crate::boolean::float_cover::{net_surface, quad_surface_from_corners};
    use crate::boolean::float_trace::clamp_overshoot;
    use crate::boolean::nary::RationalNet;

    fn fixture() -> Result<Value, String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/m017_realization_triangle.json");
        let text = std::fs::read_to_string(&path)
            .map_err(|err| format!("read m017 realization fixture: {err}"))?;
        serde_json::from_str(&text)
            .map_err(|err| format!("the m017 realization fixture is JSON: {err}"))
    }

    fn uv(value: &Value) -> Result<[f64; 2], String> {
        Ok([
            value
                .get(0usize)
                .and_then(Value::as_f64)
                .ok_or_else(|| "fixture u".to_string())?,
            value
                .get(1usize)
                .and_then(Value::as_f64)
                .ok_or_else(|| "fixture v".to_string())?,
        ])
    }

    fn point(value: &Value) -> Result<[f64; 3], String> {
        Ok([
            value
                .get(0usize)
                .and_then(Value::as_f64)
                .ok_or_else(|| "fixture x".to_string())?,
            value
                .get(1usize)
                .and_then(Value::as_f64)
                .ok_or_else(|| "fixture y".to_string())?,
            value
                .get(2usize)
                .and_then(Value::as_f64)
                .ok_or_else(|| "fixture z".to_string())?,
        ])
    }

    fn face<'a>(fixture: &'a Value, leaf: usize, index: u32) -> Result<&'a Value, String> {
        fixture
            .get("faces")
            .and_then(Value::as_array)
            .ok_or_else(|| "fixture faces".to_string())?
            .iter()
            .find(|face| {
                face.get("leaf").and_then(Value::as_u64) == Some(leaf as u64)
                    && face.get("face").and_then(Value::as_u64) == Some(index as u64)
            })
            .ok_or_else(|| format!("fixture carries face {leaf}:{index}"))
    }

    fn surface(face: &Value) -> Result<NurbsSurface<Vector4>, String> {
        if let Some(net) = face.get("net") {
            let net_value = |key: &str| {
                net.get(key)
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("fixture net array {key}"))
            };
            let knots_u: Vec<f64> = net_value("knots_u")?
                .iter()
                .map(|value| value.as_f64().ok_or_else(|| "knot".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let knots_v: Vec<f64> = net_value("knots_v")?
                .iter()
                .map(|value| value.as_f64().ok_or_else(|| "knot".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let points: Vec<[f64; 3]> = net_value("points")?
                .iter()
                .map(point)
                .collect::<Result<Vec<_>, _>>()?;
            let weights: Vec<f64> = net_value("weights")?
                .iter()
                .map(|value| value.as_f64().ok_or_else(|| "weight".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let trim_uv: Vec<[f64; 2]> = face
                .get("trim")
                .and_then(Value::as_array)
                .ok_or_else(|| "trim".to_string())?
                .iter()
                .map(uv)
                .collect::<Result<Vec<_>, _>>()?;
            let net = RationalNet::from_parts(
                net.get("degree_u")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "degree u".to_string())? as usize,
                net.get("degree_v")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "degree v".to_string())? as usize,
                knots_u,
                knots_v,
                points,
                weights,
                trim_uv,
            )
            .ok_or_else(|| "the fixture net admits".to_string())?;
            net_surface(&net).map_err(|err| format!("the fixture net converts: {err:?}"))
        } else {
            let quad = face
                .get("quad")
                .and_then(Value::as_array)
                .ok_or_else(|| "fixture quad".to_string())?;
            Ok(quad_surface_from_corners([
                point(quad.first().ok_or_else(|| "quad[0]".to_string())?)?,
                point(quad.get(1).ok_or_else(|| "quad[1]".to_string())?)?,
                point(quad.get(2).ok_or_else(|| "quad[2]".to_string())?)?,
                point(quad.get(3).ok_or_else(|| "quad[3]".to_string())?)?,
            ]))
        }
    }

    fn trim(face: &Value) -> Result<Vec<[f64; 2]>, String> {
        face.get("trim")
            .and_then(Value::as_array)
            .ok_or_else(|| "trim".to_string())?
            .iter()
            .map(uv)
            .collect()
    }

    fn measured_seed(fixture: &Value) -> Result<(Value, [f64; 3]), String> {
        let key = fixture
            .get("measured")
            .and_then(|m| m.get("seed_key"))
            .ok_or_else(|| "measured seed_key".to_string())?;
        let seed = fixture
            .get("seeds")
            .and_then(Value::as_array)
            .ok_or_else(|| "fixture seeds".to_string())?
            .iter()
            .find(|seed| seed.get("id") == Some(key))
            .ok_or_else(|| "the measured seed is present".to_string())?;
        let model = point(seed.get("model").ok_or_else(|| "seed model".to_string())?)?;
        Ok((seed.clone(), model))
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
    fn m017_measured_triangle_reproduces_on_its_exact_surfaces() -> Result<(), String> {
        let fixture = fixture()?;
        let measured = fixture
            .get("measured")
            .ok_or_else(|| "measured".to_string())?;
        let (seed, canonical) = measured_seed(&fixture)?;
        let face_21_7 = face(&fixture, 21, 7)?;
        let face_21_39 = face(&fixture, 21, 39)?;
        let face_23_28 = face(&fixture, 23, 28)?;
        let surface_21_7 = surface(face_21_7)?;
        let surface_21_39 = surface(face_21_39)?;
        let surface_23_28 = surface(face_23_28)?;
        assert_close(canonical[0], -3640.426052075025, 1.0e-15, "seed x");
        assert_close(canonical[2], 311.4501599703733, 1.0e-15, "seed z");

        // The measured seed is recorded on 23:28, 23:60 and its other face
        // 21:39; it has no stored parameter on 21:7.
        let incidents = seed
            .get("uv_incident")
            .and_then(Value::as_array)
            .ok_or_else(|| "incidents".to_string())?;
        let stored_on = |leaf: u64, index: u64| {
            incidents.iter().any(|incident| {
                let Some(pair) = incident.get(0usize) else {
                    return false;
                };
                pair.get(0usize).and_then(Value::as_u64) == Some(leaf)
                    && pair.get(1usize).and_then(Value::as_u64) == Some(index)
            })
        };
        assert!(!stored_on(21, 7), "the seed must have no 21:7 incidence");
        assert!(stored_on(23, 28), "the seed is incident to 23:28");
        let incident_23_28_val = incidents
            .iter()
            .find(|incident| {
                let Some(pair) = incident.get(0usize) else {
                    return false;
                };
                pair.get(0usize).and_then(Value::as_u64) == Some(23)
                    && pair.get(1usize).and_then(Value::as_u64) == Some(28)
            })
            .and_then(|incident| incident.get(1usize))
            .ok_or_else(|| "the 23:28 copy".to_string())?;
        let incident_23_28 = uv(incident_23_28_val)?;
        assert_close(incident_23_28[0], 2.0 / 3.0, 1.0e-15, "seed 23:28 u");
        assert_eq!(incident_23_28[1].to_bits(), 1.0f64.to_bits());
        let seed_21_39_uv = uv(measured
            .get("seed_21_39_uv")
            .ok_or_else(|| "seed_21_39_uv".to_string())?)?;
        let (seed_21_39_image, seed_21_39_residual) =
            evaluate(&surface_21_39, seed_21_39_uv, canonical)
                .ok_or_else(|| "the seed's own 21:39 placement evaluates".to_string())?;
        assert_close(
            seed_21_39_residual,
            measured
                .get("seed_21_39_residual")
                .and_then(Value::as_f64)
                .ok_or_else(|| "measured residual".to_string())?,
            1.0e-12,
            "seed 21:39 residual",
        );
        assert_close(seed_21_39_image[0], canonical[0], 1.0e-12, "seed 21:39 x");

        // The traced 21:7 endpoint keeps the march parameter (the seed has no
        // stored parameter there) and its image carries the full model gap.
        let trace_21_7_raw_uv = uv(measured
            .get("trace_21_7_raw_uv")
            .ok_or_else(|| "trace_21_7_raw_uv".to_string())?)?;
        let (trace_image, trace_residual) =
            evaluate(&surface_21_7, trace_21_7_raw_uv, canonical)
                .ok_or_else(|| "the traced 21:7 endpoint evaluates".to_string())?;
        let trace_expected = point(
            measured
                .get("trace_21_7_image")
                .ok_or_else(|| "trace_21_7_image".to_string())?,
        )?;
        for (actual, expected) in trace_image.iter().zip(trace_expected.iter()) {
            assert_close(*actual, *expected, 1.0e-12, "traced 21:7 image"); // H-3: fixture residual
        }
        assert_close(
            trace_residual,
            measured
                .get("trace_21_7_residual")
                .and_then(Value::as_f64)
                .ok_or_else(|| "measured residual".to_string())?,
            1.0e-12,
            "traced 21:7 residual",
        );

        // The same seed point realized exactly on its partner face.
        let (partner_image, partner_residual) =
            evaluate(&surface_23_28, [2.0 / 3.0, 1.0], canonical)
                .ok_or_else(|| "the partner placement evaluates".to_string())?;
        assert_close(partner_residual, 0.0, 1.0e-12, "partner residual");
        assert_close(partner_image[2], canonical[2], 1.0e-12, "partner z");

        // The measured dangling-edge snap: moving v to the authored side
        // leaves the canonical model position untouched, so the residual
        // becomes the second independent placement gap.
        let snap_21_39_uv = uv(measured
            .get("snap_21_39_uv")
            .ok_or_else(|| "snap_21_39_uv".to_string())?)?;
        let (_, snap_residual) = evaluate(&surface_21_39, snap_21_39_uv, canonical)
            .ok_or_else(|| "the snapped 21:39 placement evaluates".to_string())?;
        assert_close(
            snap_residual,
            measured
                .get("snap_21_39_residual")
                .and_then(Value::as_f64)
                .ok_or_else(|| "measured residual".to_string())?,
            1.0e-12,
            "snapped 21:39 residual",
        );

        // The mirror exit's stay point is the UNCLAMPED [u, 1.000000001];
        // the decision checks the clamped parameter. The clamped point lies on
        // the seed's authored edge (23, 59, 61) in 23:28's own chart; the raw
        // point does not.
        let raw_stay = uv(measured
            .get("stay_uv_raw")
            .ok_or_else(|| "stay_uv_raw".to_string())?)?;
        let clamped = [clamp_overshoot(raw_stay[0]), clamp_overshoot(raw_stay[1])];
        let expected_clamped = uv(measured
            .get("stay_uv_clamped")
            .ok_or_else(|| "stay_uv_clamped".to_string())?)?;
        assert_eq!(clamped[0].to_bits(), expected_clamped[0].to_bits());
        assert_eq!(clamped[1].to_bits(), expected_clamped[1].to_bits());
        let loop_23_28 = face_23_28
            .get("loop")
            .and_then(Value::as_array)
            .ok_or_else(|| "loop".to_string())?;
        let segment = |lo: u64, hi: u64| -> Result<([f64; 2], [f64; 2]), String> {
            let count = loop_23_28.len();
            let found = (0..count).find_map(|index| {
                let cur = loop_23_28.get(index)?;
                let nxt = loop_23_28.get((index + 1) % count)?;
                let a = cur.get("vertex").and_then(Value::as_u64)?;
                let b = nxt.get("vertex").and_then(Value::as_u64)?;
                ((a == lo && b == hi) || (a == hi && b == lo))
                    .then_some((cur.get("uv")?, nxt.get("uv")?))
            });
            let (u_a, u_b) = found.ok_or_else(|| "the 23:28 loop carries edge".to_string())?;
            Ok((uv(u_a)?, uv(u_b)?))
        };
        let (edge_61, edge_59) = segment(61, 59)?;
        assert!(
            point_segment_gap_uv(raw_stay, edge_61, edge_59) > 1.0e-9,
            "the unclamped stay parameter is not on the authored edge"
        );
        assert!(
            point_segment_gap_uv(clamped, edge_61, edge_59) <= 1.0e-9,
            "the clamped stay parameter is on the authored edge"
        );
        Ok(())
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
    fn m017_coplanar_cap_run_ends_land_on_the_edge_edge_event() -> Result<(), String> {
        use crate::boolean::float_trace::edge_face_roots;
        let fixture = fixture()?;
        let face_21_7 = face(&fixture, 21, 7)?;
        let face_21_39 = face(&fixture, 21, 39)?;
        let face_23_28 = face(&fixture, 23, 28)?;
        let face_23_60 = face(&fixture, 23, 60)?;
        // X from the authored profile lines (x, z) of the two walls (both
        // walls are extrusions along y; the caps lie in y = 86). The f64
        // solve agrees with an exact rational solve to 1e-13 mm.
        let quad = |face: &Value, index: usize| -> Result<[f64; 3], String> {
            let val = face
                .get("quad")
                .and_then(Value::as_array)
                .ok_or_else(|| "quad".to_string())?
                .get(index)
                .ok_or_else(|| "quad index".to_string())?;
            point(val)
        };
        let (a0, a1) = (quad(face_21_7, 0)?, quad(face_21_7, 1)?);
        let (b0, b1) = (quad(face_23_28, 0)?, quad(face_23_28, 1)?);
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
            let edge_surface = surface(edge_face)?;
            let cap_surface = surface(cap)?;
            let cap_trim = trim(cap)?;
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
                return Err(format!("{what}: no root at X {x:?}; roots {roots:?}"));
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
        Ok(())
    }

    /// Observations stay separate from accepted placements; equal UV values
    /// do not bypass evaluation, and non-finite input is never verified.
    #[test]
    fn observations_do_not_accept_and_equal_uv_still_evaluates() -> Result<(), String> {
        let fixture = fixture()?;
        let (_, canonical) = measured_seed(&fixture)?;
        let face_21_7 = face(&fixture, 21, 7)?;
        let surface_21_7 = surface(face_21_7)?;
        let mut records = Realizations::default();
        let raw = uv(fixture
            .get("measured")
            .and_then(|m| m.get("trace_21_7_raw_uv"))
            .ok_or_else(|| "trace_21_7_raw_uv".to_string())?)?;
        let record = records
            .realize(
                raw,
                canonical,
                Some(&surface_21_7),
                Some(&trim(face_21_7)?),
                RealizationMeta::new(RealizationSource::TraceMarched, Some((23, 59, 61)), false),
            )
            .ok_or_else(|| "the observed placement evaluates".to_string())?;
        assert_eq!(record.grade, P2Grade::FloatDecided);
        assert_eq!(record.validity, RealizationValidity::Verified);
        assert_close(
            record
                .residual
                .ok_or_else(|| "observed residual".to_string())?,
            fixture
                .get("measured")
                .and_then(|m| m.get("trace_21_7_residual"))
                .and_then(Value::as_f64)
                .ok_or_else(|| "measured residual".to_string())?,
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
        let accepted = records
            .accepted(0x14b6, (21, 7))
            .ok_or_else(|| "accepted".to_string())?;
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
                RealizationMeta::new(RealizationSource::TraceMarched, None, false),
            )
            .is_none());
        assert_eq!(records.rejected(), 1);
        assert!(evaluate(&surface_21_7, [f64::INFINITY, raw[1]], canonical).is_none());
        Ok(())
    }

    /// Three transverse planes meet at one point: the solve finds it from
    /// perturbed starts and places each face exactly there. Two parallel
    /// planes have no common point: the step is singular and the solve
    /// reports nothing instead of inventing one.
    #[test]
    fn triple_point_solve_meets_three_surfaces_or_refuses() -> Result<(), String> {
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
        .ok_or_else(|| "three transverse planes meet".to_string())?;
        for (actual, expected) in point.iter().zip([1.0, 2.0, 3.0].iter()) {
            assert!((actual - expected).abs() <= 1.0e-12, "point {point:?}"); // H-3: triple-point test
        }
        for (surface, uv) in [&x_plane, &y_plane, &z_plane].iter().zip(uvs) {
            let (_, residual) =
                evaluate(surface, uv, point).ok_or_else(|| "evaluates".to_string())?;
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
        Ok(())
    }
}
