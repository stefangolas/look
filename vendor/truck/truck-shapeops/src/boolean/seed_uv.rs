#![deny(clippy::unwrap_used)]

//! EC-1: one owned uv per seed identity and face, aware of the endpoint's role.
//!
//! A seed produces two images of the same model point: the stored uv on each
//! incident face and the stored `uv_other` on the partner face. The marcher's
//! corrected start can differ from the stored value by more than `POINT_TOL`,
//! so the arrangement must not trust the per-arc coordinate for a seed. This
//! module builds the identity-keyed table once per trace and settles every
//! seed endpoint to that table's value. An incident-role value is snapped to
//! the authored chart side after unification, so the exact side constraint is
//! preserved (external report `2026-11-04_slit_causal_report.md`, Lemma 4).
//!
//! Each entry is a full `realization::Realization`, not a bare parameter: the
//! exact face image, residual to the class canonical point, producer and
//! support provenance, side-incidence state and an honest grade travel with
//! the accepted uv. Consumers still read one parameter through `uv`; the
//! evidence a migration step needs is kept beside it instead of being
//! recomputed or silently dropped.
//!
//! ```text
//! @rep(entity=Seed, form=owned_uv_on_face, role=authoritative)
//! ```

use std::collections::BTreeMap;

use truck_geometry::prelude::ParametricSurface;

use super::fast_surface::SharedSurface;
use super::float_cover::{
    chart_edge_corners, face_surface, face_trim, snap_endpoint_to_side, SeedConformity,
};
use super::float_trace::{EdgeFaceSeed, FaceKey, SeedId};
use super::nary::{FaceRef, LeafSolid};
use super::realization::{EdgeKey, RealizationSource, Realizations};

/// The authored support an edge–face seed names.
fn seed_support(seed: &EdgeFaceSeed) -> EdgeKey {
    (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
}

/// The exact face surface, built at most once per face for this table.
fn ensure_surface<'a>(
    leaves: &[LeafSolid],
    surfaces: &'a mut BTreeMap<FaceKey, SharedSurface>,
    key: FaceKey,
) -> Option<&'a SharedSurface> {
    if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
        let leaf = leaves.get(key.0)?;
        let face = face_surface(leaf, FaceRef::new(key.0, key.1)).ok()?;
        slot.insert(face.surface);
    }
    surfaces.get(&key)
}

/// The authored trim polygon of one face, when it has one.
fn trim_polygon(leaves: &[LeafSolid], key: FaceKey) -> Option<Vec<[f64; 2]>> {
    let leaf = leaves.get(key.0)?;
    face_trim(leaf, FaceRef::new(key.0, key.1)).map(|trim| trim.polygon)
}

/// @rep(entity=Seed, form=owned_uv_on_face, role=authoritative)
/// Builds the owned realization table ONCE for a trace.
///
/// An incident-role entry takes a group member's stored `uv_incident` and is
/// snapped to the authored side. A partner-role entry takes a group member's
/// stored `uv_other`. When a corner identity sees the same face in both roles,
/// the incident role wins: it is the only role constrained by an exact side
/// predicate (Lemma 4). Every entry is evaluated and charged its residual even
/// when its parameter equals the stored value; a missing surface keeps the
/// accepted parameter but marks the record unverified rather than claiming a
/// successful realization.
pub(super) struct SeedUvTables<'a> {
    pub(super) seeds: &'a [EdgeFaceSeed],
    pub(super) seed_ids: &'a BTreeMap<SeedId, u64>,
    pub(super) models: &'a BTreeMap<SeedId, [f64; 3]>,
}

pub(super) struct SettleSeedTables<'a> {
    pub(super) seed_ids: &'a BTreeMap<SeedId, u64>,
    pub(super) owned: &'a Realizations,
    pub(super) seed_models: &'a BTreeMap<SeedId, [f64; 3]>,
    pub(super) surfaces: &'a BTreeMap<FaceKey, SharedSurface>,
}

pub(super) fn owned_uv_table(
    leaves: &[LeafSolid],
    tables: &SeedUvTables<'_>,
    members: &BTreeMap<usize, Vec<usize>>,
    surfaces: &mut BTreeMap<FaceKey, SharedSurface>,
    cache: &mut BTreeMap<FaceKey, Option<Vec<[f64; 2]>>>,
    stats: &mut SeedConformity,
) -> Realizations {
    let SeedUvTables {
        seeds,
        seed_ids,
        models,
    } = *tables;
    let mut realizations = Realizations::default();
    for group in members.values() {
        let Some(&first) = group.first() else {
            continue;
        };
        let Some(identity) = seeds
            .get(first)
            .and_then(|seed| seed_ids.get(&seed.id).copied())
        else {
            continue;
        };
        let mut incident: BTreeMap<FaceKey, (usize, [f64; 2])> = BTreeMap::new();
        let mut partner: BTreeMap<FaceKey, (usize, [f64; 2])> = BTreeMap::new();
        for &member in group {
            let Some(seed) = seeds.get(member) else {
                continue;
            };
            for (key, uv) in &seed.uv_incident {
                incident.entry(*key).or_insert((member, *uv));
            }
            partner
                .entry((seed.id.other_leaf, seed.id.other_face))
                .or_insert((member, seed.uv_other));
        }
        for (key, (index, uv)) in incident {
            let Some(seed) = seeds.get(index) else {
                continue;
            };
            let Some(&canonical) = models.get(&seed.id) else {
                continue;
            };
            let mut value = uv;
            let mut established = false;
            if let Some((c_lo, c_hi)) =
                chart_edge_corners(leaves, key, seed.id.edge_lo, seed.id.edge_hi, cache)
            {
                snap_endpoint_to_side(&mut value, c_lo, c_hi, stats);
                established = true;
            }
            let surface = ensure_surface(leaves, surfaces, key);
            let trim = trim_polygon(leaves, key);
            let Some(record) = realizations.realize(
                value,
                canonical,
                surface,
                trim.as_deref(),
                super::realization::RealizationMeta::new(
                    RealizationSource::SeedIncident,
                    Some(seed_support(seed)),
                    established,
                ),
            ) else {
                continue;
            };
            realizations.accept(identity, key, record);
        }
        for (key, (index, uv)) in partner {
            // The incident role wins when both roles name one face: it is the
            // only role constrained by an exact side predicate (Lemma 4).
            if realizations.uv(identity, key).is_some() {
                continue;
            }
            let Some(seed) = seeds.get(index) else {
                continue;
            };
            let Some(&canonical) = models.get(&seed.id) else {
                continue;
            };
            let surface = ensure_surface(leaves, surfaces, key);
            let trim = trim_polygon(leaves, key);
            let Some(record) = realizations.realize(
                uv,
                canonical,
                surface,
                trim.as_deref(),
                super::realization::RealizationMeta::new(
                    RealizationSource::SeedPartner,
                    Some(seed_support(seed)),
                    false,
                ),
            ) else {
                continue;
            };
            realizations.accept(identity, key, record);
        }
    }
    realizations
}

/// @rep(entity=Seed, form=owned_uv_lookup, role=derived, from=Seed.owned_uv_on_face)
/// The owned uv of `seed_id` on `key`, when the seed or its group names it.
pub(super) fn owned_endpoint(
    seed_ids: &BTreeMap<SeedId, u64>,
    owned: &Realizations,
    key: FaceKey,
    seed_id: SeedId,
) -> Option<[f64; 2]> {
    seed_ids
        .get(&seed_id)
        .and_then(|identity| owned.uv(*identity, key))
}

/// @rep(entity=Seed, form=uv_on_face_endpoint, role=derived, from=Seed.owned_uv_on_face)
/// Settles one seed arc endpoint to its owned uv, recording the residual
/// comparison when the arc's own value differed. Returns `false` when the seed
/// has no owned value on this face and the caller must keep its own fallback.
/// The accepted record's validity is checked even when the two parameters are
/// equal: equality is not evidence that the face image is valid.
pub(super) fn settle_seed_endpoint(
    key: FaceKey,
    seed_id: SeedId,
    uv: &mut [f64; 2],
    tables: &SettleSeedTables<'_>,
    stats: &mut SeedConformity,
) -> bool {
    let SettleSeedTables {
        seed_ids,
        owned,
        seed_models,
        surfaces,
    } = *tables;
    let Some(owned_value) = owned_endpoint(seed_ids, owned, key, seed_id) else {
        return false;
    };
    if let Some(record) = seed_ids
        .get(&seed_id)
        .and_then(|identity| owned.accepted(*identity, key))
    {
        if !record.verified() {
            stats.unverified_endpoints += 1;
        }
    }
    let arc_value = *uv;
    if let (Some(model), Some(surface)) = (seed_models.get(&seed_id), surfaces.get(&key)) {
        record_residual(owned_value, arc_value, *model, surface, stats);
    }
    *uv = owned_value;
    true
}

/// @rep(entity=Seed, form=uv_residual, role=derived, from=Seed.uv_on_face_endpoint)
/// Records the residual of the owned and per-arc images against the seed's
/// canonical model point. Both images are evaluated on every call; an
/// un-evaluable pair is counted instead of silently skipped.
fn record_residual(
    owned: [f64; 2],
    arc: [f64; 2],
    model: [f64; 3],
    surface: &SharedSurface,
    stats: &mut SeedConformity,
) {
    let (Some(owned_point), Some(arc_point)) =
        (finite_image(surface, owned), finite_image(surface, arc))
    else {
        stats.residual_unverified += 1;
        return;
    };
    stats.residual_checked += 1;
    if owned == arc {
        return;
    }
    stats.residual_differing += 1;
    let owned_gap = ((owned_point[0] - model[0]).powi(2)
        + (owned_point[1] - model[1]).powi(2)
        + (owned_point[2] - model[2]).powi(2))
    .sqrt();
    let arc_gap = ((arc_point[0] - model[0]).powi(2)
        + (arc_point[1] - model[1]).powi(2)
        + (arc_point[2] - model[2]).powi(2))
    .sqrt();
    if owned_gap < arc_gap {
        stats.residual_owned_better += 1;
    } else if arc_gap < owned_gap {
        stats.residual_arc_better += 1;
    } else {
        stats.residual_equal += 1;
    }
}

/// The exact surface image of one parameter, or `None` when it is not finite.
fn finite_image(surface: &SharedSurface, uv: [f64; 2]) -> Option<[f64; 3]> {
    if !uv.iter().all(|value| value.is_finite()) {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite())
        .then_some([point.x, point.y, point.z])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::boolean::nary::{CarrierClass, LeafBoundary};
    use crate::face_arrangement::{assemble_float_owned, ArcDraft, POINT_TOL};

    fn cube_boundary() -> Result<LeafBoundary, String> {
        let vertices = vec![
            [0.0, 0.0, 0.0], // H-3: cube fixture vertex
            [1.0, 0.0, 0.0], // H-3: cube fixture vertex
            [1.0, 1.0, 0.0], // H-3: cube fixture vertex
            [0.0, 1.0, 0.0], // H-3: cube fixture vertex
            [0.0, 0.0, 1.0], // H-3: cube fixture vertex
            [1.0, 0.0, 1.0], // H-3: cube fixture vertex
            [1.0, 1.0, 1.0], // H-3: cube fixture vertex
            [0.0, 1.0, 1.0], // H-3: cube fixture vertex
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        LeafBoundary::from_parts(
            vertices,
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or_else(|| "the cube must be closed and oriented".to_string())
    }

    fn seed(
        edge_leaf: usize,
        edge_lo: usize,
        edge_hi: usize,
        other: FaceKey,
        uv_incident: Vec<(FaceKey, [f64; 2])>,
        uv_other: [f64; 2],
    ) -> EdgeFaceSeed {
        EdgeFaceSeed {
            id: SeedId {
                edge_leaf,
                edge_lo,
                edge_hi,
                other_leaf: other.0,
                other_face: other.1,
                root: 0,
            },
            tau: 0.5,               // H-3: fixture edge parameter
            model: [0.5, 0.5, 0.0], // H-3: fixture model point
            uv_incident,
            uv_other,
            edge_side_gap: 0.0, // H-3: fixture gap
            broadphase_miss: false,
            other_crossed: true,
        }
    }

    fn identity_map(seeds: &[EdgeFaceSeed], identity: u64) -> BTreeMap<SeedId, u64> {
        seeds.iter().map(|seed| (seed.id, identity)).collect()
    }

    fn seed_models(seeds: &[EdgeFaceSeed]) -> BTreeMap<SeedId, [f64; 3]> {
        seeds.iter().map(|seed| (seed.id, seed.model)).collect()
    }

    fn whole_group(seeds: &[EdgeFaceSeed]) -> BTreeMap<usize, Vec<usize>> {
        BTreeMap::from([(0usize, (0..seeds.len()).collect())])
    }

    fn duplicates(certificate: &crate::face_arrangement::FaceArrangementCertificate) -> usize {
        let mut by_id: BTreeMap<u64, BTreeSet<usize>> = BTreeMap::new();
        for arc in &certificate.arcs {
            if arc.ids.len() != arc.vertices.len() {
                continue;
            }
            for (&identity, &uv) in arc.ids.iter().zip(arc.vertices.iter()) {
                let mut nearest: Option<(usize, f64)> = None;
                for (index, vertex) in certificate.dcel.vertices.iter().enumerate() {
                    let dx = vertex[0] - uv[0];
                    let dy = vertex[1] - uv[1];
                    let distance = dx * dx + dy * dy;
                    if distance <= POINT_TOL * POINT_TOL
                        && nearest.is_none_or(|(_, best)| distance < best)
                    {
                        nearest = Some((index, distance));
                    }
                }
                if let Some((index, _)) = nearest {
                    by_id.entry(identity).or_default().insert(index);
                }
            }
        }
        by_id.values().filter(|vertices| vertices.len() > 1).count()
    }

    fn bounded(certificate: &crate::face_arrangement::FaceArrangementCertificate) -> usize {
        certificate
            .dcel
            .faces
            .iter()
            .filter(|face| face.bounded)
            .count()
    }

    fn drafts(left: [f64; 2], right: [f64; 2]) -> Vec<ArcDraft> {
        vec![
            ArcDraft {
                run: 0,
                preimages: Vec::new(),
                vertices: vec![[0.5, 0.0], left], // H-3: unit-square boundary start
                tube_radius: POINT_TOL,
            },
            ArcDraft {
                run: 1,
                preimages: Vec::new(),
                vertices: vec![right, [0.5, 1.0]], // H-3: unit-square boundary end
                tube_radius: POINT_TOL,
            },
        ]
    }

    #[test]
    fn u1_the_slit_shape_collapses_to_one_vertex_and_two_cells() -> Result<(), String> {
        let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
        let seeds = vec![seed(
            0,
            0,
            1,
            (1, 0),
            vec![((0, 0), [0.5, 0.5])], // H-3: fixture incident uv
            [0.5, 0.5],                 // H-3: fixture partner uv
        )];
        let ids = identity_map(&seeds, 0xfeed);
        let models = seed_models(&seeds);
        let mut cache = BTreeMap::new();
        let mut surfaces = BTreeMap::new();
        let mut stats = SeedConformity::default();
        let owned = owned_uv_table(
            std::slice::from_ref(&leaf),
            &SeedUvTables {
                seeds: &seeds,
                seed_ids: &ids,
                models: &models,
            },
            &whole_group(&seeds),
            &mut surfaces,
            &mut cache,
            &mut stats,
        );
        // Base: the two producer images differ by 1.1e-12 > POINT_TOL. // H-3
        let base_left = [0.5 + 1.1e-12, 0.5]; // H-3: the measured split gap
        let base_right = [0.5, 0.5]; // H-3: the stored image
        let base_arcs = drafts(base_left, base_right);
        let base_ids = vec![vec![0xaaa, 0xfeed], vec![0xfeed, 0xbbb]];
        let base = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], base_arcs, base_ids) // H-3: unit-square domain
            .map_err(|err| format!("the base DCEL assembles: {err:?}"))?;
        assert_eq!(duplicates(&base), 1, "base splits the seed identity");
        assert_eq!(bounded(&base), 1, "base leaves the slit unsplit");

        // Fixed: both endpoints take the one owned partner-face value.
        let seed_id = seeds
            .first()
            .ok_or_else(|| "fixture seeds missing".to_string())?
            .id;
        let owned_value = owned_endpoint(&ids, &owned, (0, 0), seed_id)
            .ok_or_else(|| "the partner role must have an owned value".to_string())?;
        let fixed_arcs = vec![
            ArcDraft {
                run: 0,
                preimages: Vec::new(),
                vertices: vec![[0.5, 0.0], owned_value], // H-3: unit-square boundary start
                tube_radius: POINT_TOL,
            },
            ArcDraft {
                run: 1,
                preimages: Vec::new(),
                vertices: vec![owned_value, [0.5, 1.0]], // H-3: unit-square boundary end
                tube_radius: POINT_TOL,
            },
        ];
        let fixed_ids = vec![vec![0xaaa, 0xfeed], vec![0xfeed, 0xbbb]];
        let fixed = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], fixed_arcs, fixed_ids) // H-3: unit-square domain
            .map_err(|err| format!("the fixed DCEL assembles: {err:?}"))?;
        assert_eq!(duplicates(&fixed), 0, "one identity is one DCEL vertex");
        assert_eq!(bounded(&fixed), 2, "the intact chain separates the face");
        Ok(())
    }

    #[test]
    fn u2_incident_role_keeps_the_bit_exact_snapped_side() -> Result<(), String> {
        let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
        let stored = [3.2e-16, 0.5]; // H-3: measured off-side incident uv
        let seeds = vec![seed(
            0,
            0,
            1,
            (1, 0),
            vec![((0, 0), stored)],
            [0.5, 0.5], // H-3: fixture partner uv
        )];
        let ids = identity_map(&seeds, 0xbeef);
        let models = seed_models(&seeds);
        let mut cache = BTreeMap::new();
        let mut surfaces = BTreeMap::new();
        let mut stats = SeedConformity::default();
        let owned = owned_uv_table(
            std::slice::from_ref(&leaf),
            &SeedUvTables {
                seeds: &seeds,
                seed_ids: &ids,
                models: &models,
            },
            &whole_group(&seeds),
            &mut surfaces,
            &mut cache,
            &mut stats,
        );
        let seed_id = seeds
            .first()
            .ok_or_else(|| "fixture seeds missing".to_string())?
            .id;
        let value = owned_endpoint(&ids, &owned, (0, 0), seed_id)
            .ok_or_else(|| "the incident role must have an owned value".to_string())?;
        assert_eq!(value[0].to_bits(), 0.0_f64.to_bits(), "u is bit-exact 0.0"); // H-3: exact zero
                                                                                 // Arm 2 unified from the stored value and left the side: show why the
                                                                                 // snap must be applied to the one unified value.
        assert_ne!(stored[0].to_bits(), 0.0_f64.to_bits()); // H-3: exact zero
        Ok(())
    }

    #[test]
    fn u3_an_already_agreeing_seed_is_unchanged_bit_for_bit() -> Result<(), String> {
        let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
        let agreed = [0.5, 0.5]; // H-3: fixture agreed value
        let seeds = vec![seed(0, 0, 1, (1, 0), vec![((0, 0), agreed)], agreed)];
        let ids = identity_map(&seeds, 0xcafe);
        let models = seed_models(&seeds);
        let mut cache = BTreeMap::new();
        let mut surfaces = BTreeMap::new();
        let mut stats = SeedConformity::default();
        let owned = owned_uv_table(
            std::slice::from_ref(&leaf),
            &SeedUvTables {
                seeds: &seeds,
                seed_ids: &ids,
                models: &models,
            },
            &whole_group(&seeds),
            &mut surfaces,
            &mut cache,
            &mut stats,
        );
        let seed_id = seeds
            .first()
            .ok_or_else(|| "fixture seeds missing".to_string())?
            .id;
        let value = owned_endpoint(&ids, &owned, (0, 0), seed_id)
            .ok_or_else(|| "the partner role must have an owned value".to_string())?;
        assert_eq!(value[0].to_bits(), agreed[0].to_bits());
        assert_eq!(value[1].to_bits(), agreed[1].to_bits());
        Ok(())
    }
}
