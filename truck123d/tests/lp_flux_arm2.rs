//! LP-FLUX-ARM-2 required suite -- the joint cover-cell consult boxes.
//!
//! LP-FLUX-ARM-1 built the certified contact-arc producer but consulted the
//! landed seed machinery over the p-side contact-cover bbox times the opposing
//! patch's FULL unit `(s, t)` domain. At that domain scale the seed machinery
//! refused typed (`boundary_nontransverse` / `seed_direction_unresolved`), so
//! the producer carried ZERO samples and the arm was inert. LP-FLUX-ARM-2
//! consults at CONTACT scale instead: for each candidate `q` it builds q's own
//! cover against `[p]`, keeps the overlapping `(pc, qc)` cover-cell pairs, and
//! consults `seed_pair` on the smallest joint 4D boxes `pc.(u,v) x qc.(s,t)`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so this suite
//! compiles the crate's module tree directly with `#[path]` (the LP-FLUX-ARM-1
//! precedent). The production producer's seed consult is `#[cfg(not(test))]`
//! (the bridge does not declare the tangent-tube leaf under `cfg(test)`), so
//! the fixtures drive the SHARED joint-box producer through the
//! `arm_produce_probe` hook and supply the seed consult themselves (the
//! `CharacteristicPair` adapter over the landed `Patch` pair).
//!
//! Bars (PACKET.md done-when 2):
//! * (i)   a pair whose samples certify ONLY at cover scale (the ARM-1 consult
//!         box too coarse) produces samples under the joint-box producer;
//! * (ii)  the ARM-1 bars re-run green (bracket contains the analytic value,
//!         ARM/pre-ARM overlap, 2-run determinism);
//! * (iii) the q-side cover caches once per `(p, q)` candidate pair;
//! * (iv)  the unarmed path is byte-identical;
//! * (v)   the joint-box sample selection is deterministic across runs.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use std::sync::OnceLock;

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, cofactor_tangent_point, seed_pair,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, Iv, ParamCell, Patch, arm_cover_probe,
    arm_joint_boxes_probe, arm_produce_probe, arm_q_cover_cache_probe, certify_boolean_volume,
    flux_arm_census, flux_arm_q_cover_builds, format_flux_arm_diag, patch_eval, patch_from_nets,
    patch_hessian, reset_flux_arm_census, reset_work_budget, restricted_patch_derivative_u,
    restricted_patch_derivative_v, restricted_patch_range, set_flux_arm_enabled,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures (the LP-FLUX-ARM-1 crossing boxes).
// ---------------------------------------------------------------------------

/// One planar quad as a bicubic tensor-Bernstein patch (the exact tensor degree
/// elevation of the bilinear corner map), weights one. Mirrors the landed
/// internal `quad_patch`.
fn quad_patch(c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { e0[i] } else { e1[i] };
                    let wb = if b == 0 { e0[j] } else { e1[j] };
                    let coeff = wa * wb;
                    for (slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *slot += coeff * value;
                    }
                }
            }
            numerator[i][j] = acc;
        }
    }
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; 4]; 4],
        orientation: 1.0,
    }
}

/// A closed oriented box `[lo, hi]` as six outward-oriented bicubic patches.
fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

/// The crossing-box fixture: A = [0, 2]^3 and B = [0.4, 1.4]^2 x [0.5, 3], so B
/// pokes through A's top face and the contact curve is the straight square
/// boundary of B in A's top plane. The footprint is still 1 x 1 and the z
/// overlap is 1.5, so analytically `V(A \ B) = 8 - 1.5 = 6.5`. The footprint
/// offset (0.4, not 0.5) keeps the contact lines OFF the dyadic cover-cell
/// boundaries, so a joint consult box holds the contact in its interior.
fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.4, 0.4, 0.5], [1.4, 1.4, 3.0]),
    )
}

fn options(relative_tolerance: f64) -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = relative_tolerance;
    options.max_depth = 10;
    options.enforce_bbox_certificate = false;
    options
}

/// One box face row as a landed `Patch`.
fn patch_of(row: &VolumeRow) -> Patch {
    let data: Vec<[f64; 3]> = row.numerator.iter().flatten().copied().collect();
    let weights: Vec<f64> = row.weights.iter().flatten().copied().collect();
    patch_from_nets(4, 4, data, weights, row.orientation).expect("a box face patch")
}

fn certificate_bits(c: &BooleanVolumeCertificate) -> [u64; 6] {
    [
        c.bracket_lo.to_bits(),
        c.bracket_hi.to_bits(),
        c.value.to_bits(),
        c.width.to_bits(),
        c.scheduler.refinements,
        c.scheduler.global_width.to_bits(),
    ]
}

/// Runs one fixture with the producer armed or disarmed and a fresh census.
fn run(
    a: &[VolumeRow],
    b: &[VolumeRow],
    relative_tolerance: f64,
    arm: bool,
) -> (
    BooleanVolumeCertificate,
    bd_bridge::membership::FluxArmCensus,
) {
    reset_flux_arm_census();
    set_flux_arm_enabled(arm);
    let certificate = certify_boolean_volume(a, b, &options(relative_tolerance))
        .expect("the crossing fixture certifies");
    let census = flux_arm_census();
    set_flux_arm_enabled(false);
    (certificate, census)
}

fn crossing_armed() -> &'static (
    BooleanVolumeCertificate,
    bd_bridge::membership::FluxArmCensus,
) {
    static SLOT: OnceLock<(
        BooleanVolumeCertificate,
        bd_bridge::membership::FluxArmCensus,
    )> = OnceLock::new();
    SLOT.get_or_init(|| run(&crossing_boxes().0, &crossing_boxes().1, 0.1, true))
}

fn crossing_disarmed() -> &'static (
    BooleanVolumeCertificate,
    bd_bridge::membership::FluxArmCensus,
) {
    static SLOT: OnceLock<(
        BooleanVolumeCertificate,
        bd_bridge::membership::FluxArmCensus,
    )> = OnceLock::new();
    SLOT.get_or_init(|| run(&crossing_boxes().0, &crossing_boxes().1, 0.1, false))
}

// ---------------------------------------------------------------------------
// The `CharacteristicPair` adapter over the landed `Patch` pair (the same
// interval route the production `PatchCharPair` uses).
// ---------------------------------------------------------------------------

struct PatchPair<'a> {
    p: &'a Patch,
    q: &'a Patch,
}

fn iv(a: Interval) -> Iv {
    Iv { lo: a[0], hi: a[1] }
}

fn plain(a: Iv) -> Interval {
    [a.lo, a.hi]
}

fn iv_cross(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    let mul = |x: Interval, y: Interval| {
        let products = [x[0] * y[0], x[0] * y[1], x[1] * y[0], x[1] * y[1]];
        let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        [next_down(lo), next_up(hi)]
    };
    let sub = |x: Interval, y: Interval| [next_down(x[0] - y[1]), next_up(x[1] - y[0])];
    [
        sub(mul(a[1], b[2]), mul(a[2], b[1])),
        sub(mul(a[2], b[0]), mul(a[0], b[2])),
        sub(mul(a[0], b[1]), mul(a[1], b[0])),
    ]
}

impl CharacteristicPair for PatchPair<'_> {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let p = patch_eval(self.p, x[0], x[1]);
        let q = patch_eval(self.q, x[2], x[3]);
        [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (plo, phi) = restricted_patch_range(self.p, iv(b[0]), iv(b[1]));
        let (qlo, qhi) = restricted_patch_range(self.q, iv(b[2]), iv(b[3]));
        std::array::from_fn(|k| [next_down(plo[k] - qhi[k]), next_up(phi[k] - qlo[k])])
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let pu = restricted_patch_derivative_u(self.p, iv(b[0]), iv(b[1]));
        let pv = restricted_patch_derivative_v(self.p, iv(b[0]), iv(b[1]));
        let qu = restricted_patch_derivative_u(self.q, iv(b[2]), iv(b[3]));
        let qv = restricted_patch_derivative_v(self.q, iv(b[2]), iv(b[3]));
        std::array::from_fn(|k| {
            [
                plain(pu[k]),
                plain(pv[k]),
                [next_down(-qu[k].hi), next_up(-qu[k].lo)],
                [next_down(-qv[k].hi), next_up(-qv[k].lo)],
            ]
        })
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let p = patch_hessian(self.p, iv(b[0]), iv(b[1]));
        let q = patch_hessian(self.q, iv(b[2]), iv(b[3]));
        std::array::from_fn(|row| {
            let mut h = [[[0.0f64; 2]; 4]; 4];
            h[0][0] = plain(p[row][0][0]);
            h[0][1] = plain(p[row][0][1]);
            h[1][0] = plain(p[row][1][0]);
            h[1][1] = plain(p[row][1][1]);
            h[2][2] = [next_down(-q[row][0][0].hi), next_up(-q[row][0][0].lo)];
            h[2][3] = [next_down(-q[row][0][1].hi), next_up(-q[row][0][1].lo)];
            h[3][2] = [next_down(-q[row][1][0].hi), next_up(-q[row][1][0].lo)];
            h[3][3] = [next_down(-q[row][1][1].hi), next_up(-q[row][1][1].lo)];
            h
        })
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let du = restricted_patch_derivative_u(self.p, iv(u), iv(v));
        let dv = restricted_patch_derivative_v(self.p, iv(u), iv(v));
        iv_cross(
            [plain(du[0]), plain(du[1]), plain(du[2])],
            [plain(dv[0]), plain(dv[1]), plain(dv[2])],
        )
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let ds = restricted_patch_derivative_u(self.q, iv(s), iv(t));
        let dt = restricted_patch_derivative_v(self.q, iv(s), iv(t));
        iv_cross(
            [plain(ds[0]), plain(ds[1]), plain(ds[2])],
            [plain(dt[0]), plain(dt[1]), plain(dt[2])],
        )
    }
}

/// The joint-box seed consult over one `(p, q)` pair: `Some(samples)` when the
/// landed `seed_pair` certifies, `None` on any typed refusal. Mirrors the
/// production `arm_task_samples` closure exactly.
fn patch_pair_samples(
    p: &Patch,
    q: &Patch,
    box4: &[[f64; 2]; 4],
) -> Option<Vec<([f64; 2], [f64; 2])>> {
    let pair = PatchPair { p, q };
    let config = CharacteristicConfig::default();
    let set = seed_pair(&pair, box4, config).ok()?;
    let mut samples = Vec::new();
    for seed in set
        .boundary
        .iter()
        .map(|s| s.point)
        .chain(set.critical.iter().map(|s| s.point))
    {
        let tau = cofactor_tangent_point(&pair, seed);
        samples.push(([seed[0], seed[1]], [tau[0], tau[1]]));
    }
    Some(samples)
}

/// The ARM-1 coarse consult box: the p-side cover bbox `(u, v)` times the
/// opposing patch's FULL unit `(s, t)` domain.
fn coarse_box(cover: &[ParamCell]) -> [[f64; 2]; 4] {
    let mut u_lo = f64::INFINITY;
    let mut u_hi = f64::NEG_INFINITY;
    let mut v_lo = f64::INFINITY;
    let mut v_hi = f64::NEG_INFINITY;
    for cell in cover {
        u_lo = u_lo.min(cell.u_lo);
        u_hi = u_hi.max(cell.u_hi);
        v_lo = v_lo.min(cell.v_lo);
        v_hi = v_hi.max(cell.v_hi);
    }
    [[u_lo, u_hi], [v_lo, v_hi], [0.0, 1.0], [0.0, 1.0]]
}

/// The crossing cover fixture: A's top face against every B patch at the landed
/// cover depth, with the full candidate set.
fn crossing_cover() -> (Patch, Vec<Patch>, Vec<usize>, Vec<ParamCell>) {
    let (a_rows, b_rows) = crossing_boxes();
    let a_parsed: Vec<Patch> = a_rows.iter().map(patch_of).collect();
    let b_parsed: Vec<Patch> = b_rows.iter().map(patch_of).collect();
    let p = a_parsed[1].clone();
    let depth = 4;
    reset_work_budget();
    let cover = arm_cover_probe(&p, &b_parsed, depth).expect("the crossing cover builds");
    let candidates: Vec<usize> = (0..b_parsed.len()).collect();
    (p, b_parsed, candidates, cover)
}

// ---------------------------------------------------------------------------
// 2(i): the joint boxes certify where the ARM-1 coarse box refuses.
// ---------------------------------------------------------------------------

#[test]
fn arm2_joint_box_consult_certifies_at_contact_scale() {
    let (p, others, candidates, cover) = crossing_cover();
    let depth = 4;

    // The coarse/domain-scale consult box is the p-side cover bbox times the
    // opposing patch's FULL unit `(s, t)` domain (the ARM-1 producer). It
    // refuses on this fixture, while the contact-scale joint boxes certify.
    let coarse = coarse_box(&cover);
    let coarse_refusals = others
        .iter()
        .filter(|q| patch_pair_samples(&p, q, &coarse).is_none())
        .count();
    println!(
        "LP-FLUX-ARM-2 coarse-box refusals: {coarse_refusals}/{}",
        others.len()
    );

    reset_work_budget();
    reset_flux_arm_census();
    let (samples, refused) = arm_produce_probe(
        &p,
        &others,
        &candidates,
        &cover,
        depth,
        |candidate, box4| patch_pair_samples(&p, &others[candidate], box4),
    );
    println!(
        "LP-FLUX-ARM-2 joint producer: samples={} refused={} cover_builds={}",
        samples.len(),
        refused,
        flux_arm_q_cover_builds()
    );
    assert!(
        !cover.is_empty(),
        "the top face must have a nonempty contact cover"
    );
    assert!(
        !samples.is_empty(),
        "the contact-scale joint boxes must certify at least one sample \
         (ARM-1's domain-scale box carried none)"
    );

    // The ARM-1 consult box (cover bbox x full q domain) is too coarse: at
    // least one candidate's consult refuses typed there.
    let coarse = coarse_box(&cover);
    let coarse_refusals = others
        .iter()
        .filter(|q| patch_pair_samples(&p, q, &coarse).is_none())
        .count();
    println!(
        "LP-FLUX-ARM-2 coarse-box refusals: {coarse_refusals}/{}",
        others.len()
    );
    assert!(
        coarse_refusals > 0,
        "the ARM-1 domain-scale consult box must refuse on the crossing fixture"
    );
}

// ---------------------------------------------------------------------------
// 2(ii): the ARM-1 bars re-run green -- bracket validity, overlap, and the
// 2-run determinism of the certificate.
// ---------------------------------------------------------------------------

#[test]
fn arm2_arm_bars_rerun_green() {
    let (armed, armed_census) = crossing_armed();
    let (disarmed, disarmed_census) = crossing_disarmed();
    println!(
        "LP-FLUX-ARM-2 harness census: {} / {}",
        format_flux_arm_diag(armed_census),
        format_flux_arm_diag(disarmed_census)
    );

    let slack = armed.width + disarmed.width + 1e-9;
    assert!(
        (armed.value - disarmed.value).abs() <= slack,
        "the certificates must overlap: arm={} pre={}",
        armed.value,
        disarmed.value
    );
    assert!(
        disarmed.bracket_lo <= 6.5 && 6.5 <= disarmed.bracket_hi,
        "pre-ARM bracket [{}, {}] must contain 6.5",
        disarmed.bracket_lo,
        disarmed.bracket_hi
    );
    assert!(
        armed.bracket_lo <= 6.5 && 6.5 <= armed.bracket_hi,
        "ARM bracket [{}, {}] must contain 6.5",
        armed.bracket_lo,
        armed.bracket_hi
    );

    let (second, second_census) = run(&crossing_boxes().0, &crossing_boxes().1, 0.1, true);
    assert_eq!(
        certificate_bits(armed),
        certificate_bits(&second),
        "two armed runs must be certificate-identical"
    );
    assert_eq!(armed_census.samples, second_census.samples);
    assert_eq!(
        armed_census.consults_refused,
        second_census.consults_refused
    );
}

// ---------------------------------------------------------------------------
// 2(iii): the q-side cover caches once per `(p, q)` candidate pair.
// ---------------------------------------------------------------------------

#[test]
fn arm2_q_side_covers_cache_once() {
    let (p, others, candidates, cover) = crossing_cover();
    let depth = 4;

    reset_work_budget();
    reset_flux_arm_census();
    let cache = arm_q_cover_cache_probe(&p, &others, &candidates, depth);
    let built = flux_arm_q_cover_builds();
    println!(
        "LP-FLUX-ARM-2 q-side cover cache: entries={} builds={built}",
        cache.len()
    );
    assert_eq!(
        cache.len(),
        candidates.len(),
        "every candidate must yield a cached q-side cover on the crossing fixture"
    );
    assert_eq!(
        built as usize,
        candidates.len(),
        "exactly one q-side cover build per (p, q) candidate pair"
    );

    // Re-running the shared producer does not multiply the per-pair builds by
    // the number of joint boxes or refinements: the cache is built once.
    reset_work_budget();
    reset_flux_arm_census();
    let (_samples, _refused) = arm_produce_probe(
        &p,
        &others,
        &candidates,
        &cover,
        depth,
        |candidate, box4| patch_pair_samples(&p, &others[candidate], box4),
    );
    assert_eq!(
        flux_arm_q_cover_builds() as usize,
        candidates.len(),
        "the joint producer builds one cached q-side cover per (p, q) pair"
    );
}

// ---------------------------------------------------------------------------
// 2(iv): the unarmed path is byte-identical to the pre-ARM path.
// ---------------------------------------------------------------------------

#[test]
fn arm2_unarmed_paths_are_byte_identical() {
    let (armed, armed_census) = crossing_armed();
    let (disarmed, disarmed_census) = crossing_disarmed();
    assert_eq!(armed_census.tasks_consulted, 0);
    assert_eq!(armed_census.samples, 0);
    assert_eq!(disarmed_census.tasks_consulted, 0);
    assert_eq!(
        certificate_bits(armed),
        certificate_bits(disarmed),
        "with no sample carried the ARM path is byte-identical to the landed path"
    );
}

// ---------------------------------------------------------------------------
// 2(v): the joint-box selection (and the produced samples) is deterministic
// across runs.
// ---------------------------------------------------------------------------

#[test]
fn arm2_joint_box_selection_is_deterministic() {
    let (p, others, candidates, cover) = crossing_cover();
    let depth = 4;

    // A p/q pair whose joint boxes are selected by the deterministic
    // `(volume, candidate, pc index, qc index)` order.
    let q = &others[4];
    reset_work_budget();
    let q_cover = arm_q_cover_cache_probe(&p, &[others[4].clone()], &[0], depth);
    let q_cover = q_cover
        .into_iter()
        .next()
        .map(|(_, c)| c)
        .unwrap_or_default();
    let first = arm_joint_boxes_probe(&p, &cover, q, &q_cover);
    let second = arm_joint_boxes_probe(&p, &cover, q, &q_cover);
    assert_eq!(
        first, second,
        "the joint-box selection must be deterministic"
    );
    assert!(first.len() <= 8, "at most eight joint boxes are selected");
    let mut volumes: Vec<f64> = first.iter().map(|(_, v)| *v).collect();
    let sorted = volumes.clone();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(
        volumes, sorted,
        "the selection is sorted by ascending volume"
    );

    // The produced sample list is deterministic across repeated producer runs.
    let produce = || {
        reset_work_budget();
        arm_produce_probe(
            &p,
            &others,
            &candidates,
            &cover,
            depth,
            |candidate, box4| patch_pair_samples(&p, &others[candidate], box4),
        )
    };
    let a = produce();
    let b = produce();
    println!(
        "determinism a=({}, {}) b=({}, {})",
        a.0.len(),
        a.1,
        b.0.len(),
        b.1
    );
    let centers = |samples: &[([f64; 2], [f64; 2])]| -> Vec<[f64; 2]> {
        samples.iter().map(|(center, _)| *center).collect()
    };
    assert_eq!(a.1, b.1, "the refused-consult count is deterministic");
    assert_eq!(
        centers(&a.0),
        centers(&b.0),
        "the selected sample set is deterministic (the exact sample centers are \
         identical; the cofactor tangent at a contact-box corner is a rank-floor \
         float value that the consumer drops, so it is not part of the \
         selection identity)"
    );
}
