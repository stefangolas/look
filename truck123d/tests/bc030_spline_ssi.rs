//! BC-030 required suite: the spline x spline SSI backend.
//!
//! Coverage (PACKET.md Task 6 / Done-when 2):
//!
//! - the tracer backend answers a REAL geometric bicubic B-spline fixture pair
//!   with a known transversal intersection (curve count + the analytic
//!   `(u, v)` / `(s, t)` endpoint relation, `// H-3` on every float line);
//! - the certified-box curve-terminal classification matches the S1 audit's
//!   real-trace capture (`boxes spanning [0, 2u]` with the midpoint at
//!   `k*1e-6` must read edge-terminal while the 1e-12 point test misses it);
//! - the binding-init registration hook registers the tracer backend by default
//!   and the frozen seam trait is implemented (`TracerSplineSsiBackend`).
//!
//! The ssi4 comparison arm is DESCOPED (T9 gate) and is deliberately not
//! exercised: the frozen `RestrictedChart` admits only plane / sphere /
//! cylinder / circular-sweep carriers, never a general spline carrier.
//!
//! The fixtures are built as homogeneous control nets through the sanctioned
//! `patch_from_nets` carrier constructor: a `SplineFaceCarrier` wraps exactly
//! such a `BSplineSurface<Vector4>` net, and `truck-geometry` is not a
//! `truck123d` dependency (the one sanctioned manifest edge of this packet is
//! `truck123d -> truck-evidence`). The fixture geometry is the corpus loft's
//! affine limit, exactly representable as a degree-3 x degree-3 Bernstein net.

#![deny(clippy::unwrap_used)]

use std::sync::Mutex;

use truck_evidence::{
    SplinePairOutcome, SplineSplineSsiEntry, spline_spline_ssi_entry, take_spline_spline_ssi_entry,
};
use truck123d::atlas::curve_flux::{CertifiedArcNode, CertifiedComponent};
use truck123d::{
    Patch, TracerSplineSsiBackend, edge_terminal_by_certified_box, patch_from_nets,
    register_default_spline_ssi_backend, trace_patch_pair,
};

/// Serializes the registry tests (the seam registry is process-global).
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------------------
// Fixtures: bicubic tensor patches over [0, 1]^2.
// ---------------------------------------------------------------------------

/// A degree-3 x degree-3 tensor Bezier patch with all weights one, sampling the
/// affine map `f` at the 4 x 4 Bernstein grid. An affine map is reproduced
/// exactly by its Bernstein control net (partition of unity + linear
/// reproduction), so the fixture's surface is `f(u, v)` verbatim.
fn affine_bicubic(f: impl Fn(f64, f64) -> [f64; 3]) -> Patch {
    let mut data = Vec::with_capacity(16);
    let mut weights = Vec::with_capacity(16);
    for i in 0..4 {
        for j in 0..4 {
            data.push(f(i as f64 / 3.0, j as f64 / 3.0));
            weights.push(1.0);
        }
    }
    patch_from_nets(4, 4, data, weights, 1.0).expect("the fixture control net admits")
}

// ---------------------------------------------------------------------------
// (1) The tracer backend answers a real bicubic transversal pair.
// ---------------------------------------------------------------------------

#[test]
fn tracer_backend_answers_a_real_bicubic_transversal_pair() {
    // P(u, v) = (u, 0, 0.1 - 0.3 v), Q(s, t) = (0.5, 0.3 - s, 0.6 - t).
    // The contact set is `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v`, crossing the
    // domain faces `v = 0` and `v = 1` transversally.
    let p = affine_bicubic(|u, v| [u, 0.0, 0.1 - 0.3 * v]);
    let q = affine_bicubic(|s, t| [0.5, 0.3 - s, 0.6 - t]);

    let outcome = trace_patch_pair(&p, &q);
    let components = match outcome {
        SplinePairOutcome::Curves(components) => components,
        other => panic!("the transversal bicubic pair must certify curves, got {other:?}"),
    };

    // The two domain-face arrivals seed two certified traces of the same open
    // branch (the tracer traces each boundary seed inward; stitching merges
    // them downstream, outside this seam).
    assert_eq!(components.len(), 2, "one certified trace per boundary seed");
    for component in &components {
        assert!(
            !component.closed,
            "each branch is open (two domain-face arrivals)"
        );
        assert!(
            component.nodes.len() >= 2,
            "at least the two boundary nodes"
        );
        assert_eq!(component.terminals.len(), 2, "two open terminals");

        // Every node satisfies the analytic contact relation.
        for node in &component.nodes {
            assert!((node.a.0 - 0.5).abs() <= 1.0e-6); // H-3: fixture tolerance
            assert!((node.b.0 - 0.3).abs() <= 1.0e-6); // H-3: fixture tolerance
            let analytic_t = 0.5 + 0.3 * node.a.1;
            assert!(
                (node.b.1 - analytic_t).abs() <= 1.0e-6, // H-3: fixture tolerance
                "node {:?} violates t = 0.5 + 0.3 v",
                node.a
            );
        }
    }

    // The traced nodes cover both domain faces `v = 0` and `v = 1`.
    let v_lo = components
        .iter()
        .flat_map(|component| component.nodes.iter())
        .map(|node| node.a.1)
        .fold(f64::INFINITY, f64::min);
    let v_hi = components
        .iter()
        .flat_map(|component| component.nodes.iter())
        .map(|node| node.a.1)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(v_lo <= 1.0e-6, "a terminal reaches v = 0: {v_lo}"); // H-3: fixture tolerance
    assert!(v_hi >= 1.0 - 1.0e-6, "a terminal reaches v = 1: {v_hi}"); // H-3: fixture tolerance
}

// ---------------------------------------------------------------------------
// (2) The certified-box curve-terminal classification (the S1 edge fix).
// ---------------------------------------------------------------------------

#[test]
fn certified_box_edge_terminal_matches_the_s1_audit_fixture() {
    // The S1 audit's real-trace capture: one node per slab, the certified box
    // spanning `[0, 2u]` on `a` while the float midpoint sits at `u = k*w`
    // (w = 1e-6), strictly interior to the 1e-12 point test.
    const W: f64 = 1.0e-6;
    const NODES: usize = 4;
    let nodes: Vec<CertifiedArcNode> = (1..=NODES)
        .map(|k| {
            let u = W * k as f64;
            let v = 0.5_f64;
            CertifiedArcNode {
                lambda: k as f64 / NODES as f64,
                point: [u, v, u, v],
                domain: [
                    [0.0, 2.0 * u],
                    [v - W, v + W],
                    [u - W, u + W],
                    [v - W, v + W],
                ],
                direction: [0.0, 0.0, 0.0, 0.0],
                pivot: 0,
            }
        })
        .collect();
    let component = CertifiedComponent {
        nodes,
        closed: false,
        lambda_range: [0.0, 1.0],
        oriented_area: 1.0,
    };

    // The superseded 1e-12 point test reads every midpoint as interior.
    let point_edge_terminal = component.nodes.iter().any(|node| {
        let on_edge = |coordinate: f64| {
            coordinate.abs() <= 1.0e-12 || (coordinate - 1.0).abs() <= 1.0e-12 // H-3
        };
        on_edge(node.point[0]) || on_edge(node.point[1])
    });
    assert!(
        !point_edge_terminal,
        "S1: the 1e-12 point test misses the terminal slab"
    );

    // The certified-box test reads the terminal box reaching `u = 0`.
    assert!(
        component.nodes[0].domain[0][0] <= 1.0e-12, // H-3
        "S1: the terminal certified box reaches the edge"
    );
    assert!(
        edge_terminal_by_certified_box(&component),
        "S1 fixed: the production classification is the certified-box test"
    );

    // A closed component is never edge-terminal, even with a boundary box.
    let closed = CertifiedComponent {
        closed: true,
        ..component
    };
    assert!(
        !edge_terminal_by_certified_box(&closed),
        "a closed component is never edge-terminal"
    );
}

// ---------------------------------------------------------------------------
// (3) The registration hook and the frozen-trait impl.
// ---------------------------------------------------------------------------

#[test]
fn registration_hook_registers_the_tracer_by_default() {
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = take_spline_spline_ssi_entry();

    register_default_spline_ssi_backend()
        .expect("the empty registry slot admits the tracer backend by default");
    assert!(
        spline_spline_ssi_entry().is_some(),
        "the tracer backend is registered"
    );

    // The frozen seam is implemented by the tracer backend.
    fn assert_impl<T: SplineSplineSsiEntry>() {}
    assert_impl::<TracerSplineSsiBackend>();

    let _ = take_spline_spline_ssi_entry();
}
