//! Resolution-aware contraction of sub-resolution intersection structure.
//!
//! The certified seed classes (one name per point, decided by construction,
//! certified crossing or exact coincidence) are never changed here. Given an
//! explicit modelling resolution `delta` (a physical length, independent of
//! where the model sits), this module proposes contractions of intersection
//! structure smaller than `delta`, validates each proposal as a whole, and
//! returns an original-to-resolved name map plus the traced arcs the
//! contraction removes. Nothing is contracted when `delta` is zero (strict
//! mode).
//!
//! Two restricted contractions:
//!
//! - **Short arc** (two edges passing within `delta` without meeting): a
//!   traced arc whose two end seeds are different points, whose whole
//!   polyline is shorter than `delta`, contracts to one point; every traced
//!   arc whose two ends fall in the contracted group must itself qualify,
//!   and the group's diameter must stay within `delta`.
//! - **Vertex neighbourhood** (roots on edges incident to an authored vertex
//!   V, within `delta` of V): every such root, and every traced arc between
//!   two of them, contracts onto V in one step. Every arc leaving the
//!   neighbourhood keeps its other end and now ends at V, which must lie
//!   within `delta` of both faces of that arc (certified point-on-surface).
//!
//! A proposal that fails any check is dropped entirely (atomic). Proximity
//! only makes a structure eligible; the structure (a traced arc joining the
//! points, or edges incident to the vertex) is the reason for the
//! contraction. Every contraction is logged with its members, its resolved
//! name and its displacement bound.

use std::collections::{BTreeMap, BTreeSet};

use truck_geometry::prelude::ParametricSurface;

use super::float_trace::{SeedId, TraceOutcome};
use super::incidence::Incidence;

/// The modelling resolution in model units (mm): `LOOK_RESOLUTION_UM`
/// micrometres, 0 (strict) when unset or not a positive number.
pub(super) fn resolution() -> f64 {
    use std::sync::OnceLock;
    static DELTA: OnceLock<f64> = OnceLock::new();
    *DELTA.get_or_init(|| {
        std::env::var("LOOK_RESOLUTION_UM")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map_or(0.0, |um| um * 1.0e-3)
    })
}

/// One committed contraction.
#[derive(Clone, Debug)]
pub(super) struct Contraction {
    pub(super) kind: &'static str,
    /// The certified names contracted (seed classes).
    pub(super) members: Vec<u64>,
    /// The name they now resolve to.
    pub(super) resolved: u64,
    /// Traced arcs removed (both copies) by the contraction.
    pub(super) arcs: Vec<usize>,
    /// The largest distance from any contracted point (members and points
    /// of removed arcs) to the resolved point.
    pub(super) bound: f64,
}

/// The original-to-resolved map produced by [`resolve`].
#[derive(Clone, Debug, Default)]
pub(super) struct Resolution {
    /// Seed class -> (resolved seed class, its model point).
    pub(super) class_map: BTreeMap<u64, (u64, [f64; 3])>,
    /// Seed class -> (authored vertex class, its point).
    pub(super) vertex_map: BTreeMap<u64, (u64, [f64; 3])>,
    /// Traced arcs (ordinals) the contractions remove.
    pub(super) dropped_arcs: BTreeSet<usize>,
    pub(super) log: Vec<Contraction>,
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The 3D polyline of a traced arc on its left face.
fn polyline(incidence: &Incidence, arc: &super::float_trace::TraceArc) -> Option<Vec<[f64; 3]>> {
    let region = incidence.region(arc.pair.0)?;
    Some(
        arc.left_points
            .iter()
            .map(|uv| {
                let p = region.surface().subs(uv[0], uv[1]);
                [p.x, p.y, p.z]
            })
            .collect(),
    )
}

fn length(points: &[[f64; 3]]) -> f64 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// A hash of the certified seed classes (the partition of seeds into names),
/// independent of `delta`: equal across resolution settings by construction.
pub(super) fn certified_hash(ids: &BTreeMap<SeedId, u64>) -> u64 {
    // FNV-1a over (seed key, class) in seed order
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |x: u64| {
        for byte in x.to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for (seed, class) in ids {
        eat(seed.edge_leaf as u64);
        eat(seed.edge_lo as u64);
        eat(seed.edge_hi as u64);
        eat(seed.other_leaf as u64);
        eat(u64::from(seed.other_face));
        eat(seed.root as u64);
        eat(*class);
    }
    h
}

/// Proposes, validates and commits the contractions at resolution `delta`.
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve(
    trace: &TraceOutcome,
    ids: &BTreeMap<SeedId, u64>,
    models: &BTreeMap<SeedId, [f64; 3]>,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
    incidence: &Incidence,
    delta: f64,
) -> Resolution {
    let mut out = Resolution::default();
    if !(delta > 0.0) {
        return out;
    }
    let class_point: BTreeMap<u64, [f64; 3]> = ids
        .iter()
        .filter_map(|(seed, class)| Some((*class, *models.get(seed)?)))
        .collect();
    let class_of = |seed: Option<SeedId>| seed.and_then(|s| ids.get(&s).copied());
    // the traced arcs between two seed classes, with their 3D polylines
    let mut arcs: Vec<(usize, u64, u64, Vec<[f64; 3]>)> = Vec::new();
    for (ordinal, arc) in trace.arcs.iter().enumerate() {
        if arc.closed {
            continue;
        }
        let (Some(a), Some(b)) = (class_of(arc.start), class_of(arc.end)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let Some(points) = polyline(incidence, arc) else {
            continue;
        };
        arcs.push((ordinal, a, b, points));
    }

    // Short-arc contraction: union the classes joined by short arcs.
    let short: Vec<usize> = (0..arcs.len())
        .filter(|&i| {
            let (_, a, b, points) = &arcs[i];
            let (Some(pa), Some(pb)) = (class_point.get(a), class_point.get(b)) else {
                return false;
            };
            length(points) <= delta && dist(*pa, *pb) <= delta
        })
        .collect();
    let mut parent: BTreeMap<u64, u64> = BTreeMap::new();
    fn root(parent: &mut BTreeMap<u64, u64>, x: u64) -> u64 {
        let mut r = x;
        while let Some(&p) = parent.get(&r) {
            if p == r {
                break;
            }
            r = p;
        }
        parent.insert(x, r);
        r
    }
    for &i in &short {
        let (_, a, b, _) = &arcs[i];
        let (ra, rb) = (root(&mut parent, *a), root(&mut parent, *b));
        if ra != rb {
            let (keep, drop) = (ra.min(rb), ra.max(rb));
            parent.insert(drop, keep);
            parent.entry(keep).or_insert(keep);
        }
    }
    let mut groups: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let classes: Vec<u64> = parent.keys().copied().collect();
    for class in classes {
        let r = root(&mut parent, class);
        groups.entry(r).or_default().insert(class);
    }
    let mut contracted: BTreeSet<u64> = BTreeSet::new();
    for (rep, members) in &groups {
        if members.len() < 2 {
            continue;
        }
        let Some(&at) = class_point.get(rep) else {
            continue;
        };
        let points: Vec<[f64; 3]> = members
            .iter()
            .filter_map(|m| class_point.get(m).copied())
            .collect();
        let diameter = points
            .iter()
            .flat_map(|p| points.iter().map(move |q| dist(*p, *q)))
            .fold(0.0f64, f64::max);
        // every arc with both ends in the group must be a short arc
        let internal: Vec<usize> = (0..arcs.len())
            .filter(|&i| members.contains(&arcs[i].1) && members.contains(&arcs[i].2))
            .collect();
        let all_short = internal.iter().all(|i| short.contains(i));
        if diameter > delta || !all_short {
            super::witness::event("resolution", "short_arc_refused"); // @witness(resolution.short_arc_refused)
            continue;
        }
        let bound = internal
            .iter()
            .flat_map(|&i| arcs[i].3.iter().copied())
            .chain(points.iter().copied())
            .map(|p| dist(p, at))
            .fold(0.0f64, f64::max);
        for m in members {
            if m != rep {
                out.class_map.insert(*m, (*rep, at));
            }
            contracted.insert(*m);
        }
        let removed: Vec<usize> = internal.iter().map(|&i| arcs[i].0).collect();
        out.dropped_arcs.extend(removed.iter().copied());
        super::witness::event("resolution", "short_arc_contracted"); // @witness(resolution.short_arc_contracted)
        out.log.push(Contraction {
            kind: "short_arc",
            members: members.iter().copied().collect(),
            resolved: *rep,
            arcs: removed,
            bound,
        });
    }

    // Vertex-neighbourhood contraction: roots on edges incident to an
    // authored vertex, within delta of it, contract onto it with every arc
    // between them.
    let mut near: BTreeMap<(usize, usize), BTreeSet<u64>> = BTreeMap::new();
    let mut claims: BTreeMap<u64, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (seed, class) in ids {
        if contracted.contains(class) {
            continue;
        }
        let Some(&p) = class_point.get(class) else {
            continue;
        };
        for v in [seed.edge_lo, seed.edge_hi] {
            let key = (seed.edge_leaf, v);
            let Some(&q) = vertex_points.get(&key) else {
                continue;
            };
            let gap = dist(p, q);
            if gap <= delta && gap > super::incidence::exact_at(&[p, q]) {
                near.entry(key).or_default().insert(*class);
                claims.entry(*class).or_default().insert(key);
            }
        }
    }
    'vertex: for (key, members) in &near {
        let (Some(&vid), Some(&v)) = (vertex_ids.get(key), vertex_points.get(key)) else {
            continue;
        };
        // a root near two vertices belongs to neither neighbourhood
        if members
            .iter()
            .any(|m| claims.get(m).is_some_and(|c| c.len() > 1))
        {
            super::witness::event("resolution", "vertex_neighbourhood_ambiguous"); // @witness(resolution.vertex_neighbourhood_ambiguous)
            continue;
        }
        let mut removed = Vec::new();
        let mut bound = members
            .iter()
            .filter_map(|m| class_point.get(m))
            .map(|p| dist(*p, v))
            .fold(0.0f64, f64::max);
        for (ordinal, a, b, points) in &arcs {
            let (ina, inb) = (members.contains(a), members.contains(b));
            if ina && inb {
                // an internal arc must lie within delta of V everywhere
                let reach = points.iter().map(|p| dist(*p, v)).fold(0.0f64, f64::max);
                if reach > delta {
                    super::witness::event("resolution", "vertex_internal_arc_too_long"); // @witness(resolution.vertex_internal_arc_too_long)
                    continue 'vertex;
                }
                bound = bound.max(reach);
                removed.push(*ordinal);
            } else if ina || inb {
                // an external arc now ends at V: V must lie on both its faces
                let Some(arc) = trace.arcs.get(*ordinal) else {
                    continue 'vertex;
                };
                for face in [arc.pair.0, arc.pair.1] {
                    let Some(region) = incidence.region(face) else {
                        continue 'vertex;
                    };
                    match region.certified_on_surface(v, delta) {
                        Some((super::enclosure::Decision::On { .. }, true)) => {}
                        _ => {
                            super::witness::event("resolution", "vertex_off_external_face"); // @witness(resolution.vertex_off_external_face)
                            continue 'vertex;
                        }
                    }
                }
            }
        }
        for m in members {
            out.vertex_map.insert(*m, (vid, v));
        }
        out.dropped_arcs.extend(removed.iter().copied());
        super::witness::event("resolution", "vertex_neighbourhood_contracted"); // @witness(resolution.vertex_neighbourhood_contracted)
        out.log.push(Contraction {
            kind: "vertex_neighbourhood",
            members: members.iter().copied().collect(),
            resolved: vid,
            arcs: removed,
            bound,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_mode_contracts_nothing() {
        let trace = TraceOutcome::default();
        let incidence = Incidence::build(&[]);
        let r = resolve(
            &trace,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &incidence,
            0.0,
        );
        assert!(r.class_map.is_empty() && r.vertex_map.is_empty() && r.dropped_arcs.is_empty());
    }

    #[test]
    fn the_certified_hash_ignores_nothing_and_depends_on_the_partition() {
        let seed = |root: usize| SeedId {
            edge_leaf: 0,
            edge_lo: 1,
            edge_hi: 2,
            other_leaf: 1,
            other_face: 0,
            root,
        };
        let a: BTreeMap<SeedId, u64> = [(seed(0), 7), (seed(1), 7)].into_iter().collect();
        let b: BTreeMap<SeedId, u64> = [(seed(0), 7), (seed(1), 8)].into_iter().collect();
        assert_eq!(certified_hash(&a), certified_hash(&a.clone()));
        assert_ne!(certified_hash(&a), certified_hash(&b));
    }
}
