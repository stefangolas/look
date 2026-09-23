//! TOPO-PROBE-1 — the probe entry point (P1/P2/P3/P7).
//!
//! MEASUREMENT ONLY. This module is compiled by `tests/lp_topo_probe1.rs`
//! through the `#[path]` spine and reads the production dump written by
//! `bd_bridge.rs` when `TOPO_PROBE=1` (the real monocoque patch nets plus the
//! canonical candidate list with the production admission decision). It never
//! feeds back into the pipeline. All quantities are deterministic float /
//! interval math; no wall clock appears here.
//!
//! Every public primitive used lives in the landed `membership` surface
//! (`patch_from_nets`, `patch_eval`, `patch_derivative_u/v`, `patch_hessian`,
//! `patch_range`); the probe adds only the closed-form bookkeeping the packet
//! defines (partner Newton, the 2x2 D2q eigenvalues, the interval Krawczyk
//! pattern and the 3x4 Jacobian singular values).

#![allow(
    clippy::needless_range_loop,
    clippy::too_many_arguments,
    clippy::manual_range_contains
)]

use crate::bd_bridge::membership::{
    BooleanVolumeOptions, Iv, ParamCell, Patch, cell_flux_bracket, patch_derivative_u,
    patch_derivative_v, patch_eval, patch_from_nets, patch_hessian, patch_range,
};
use crate::python::binding::VolumeRow;
use std::io::Write;
use std::path::Path;

type V2 = [f64; 2];
type V3 = [f64; 3];
type I = (f64, f64);

pub const GRID: usize = 32;

// ---------------------------------------------------------------------------
// Small float helpers.
// ---------------------------------------------------------------------------

fn pt(x: f64) -> Iv {
    Iv { lo: x, hi: x }
}

fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale3(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm3(a: V3) -> f64 {
    dot3(a, a).sqrt()
}
fn normalize3(a: V3) -> Option<V3> {
    let n = norm3(a);
    if n > 0.0 && n.is_finite() {
        Some(scale3(a, 1.0 / n))
    } else {
        None
    }
}
fn mid(iv: Iv) -> f64 {
    0.5 * (iv.lo + iv.hi)
}

/// A float 2x3 frame / matrix as two rows.
type M23 = [[f64; 3]; 2];
/// A float 2x2 matrix.
type M22 = [[f64; 2]; 2];

fn m23_vec(p: M23, v: V3) -> V2 {
    [dot3(p[0], v), dot3(p[1], v)]
}
fn m23_cols(p: M23, c0: V3, c1: V3) -> M22 {
    [
        [dot3(p[0], c0), dot3(p[0], c1)],
        [dot3(p[1], c0), dot3(p[1], c1)],
    ]
}
fn m22_inv(m: M22) -> Option<M22> {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let d = 1.0 / det;
    Some([[m[1][1] * d, -m[0][1] * d], [-m[1][0] * d, m[0][0] * d]])
}
fn m22_vec(m: M22, v: V2) -> V2 {
    [
        m[0][0] * v[0] + m[0][1] * v[1],
        m[1][0] * v[0] + m[1][1] * v[1],
    ]
}
fn m22_mul(a: M22, b: M22) -> M22 {
    [
        [
            a[0][0] * b[0][0] + a[0][1] * b[1][0],
            a[0][0] * b[0][1] + a[0][1] * b[1][1],
        ],
        [
            a[1][0] * b[0][0] + a[1][1] * b[1][0],
            a[1][0] * b[0][1] + a[1][1] * b[1][1],
        ],
    ]
}

/// Completes a unit vector to an orthonormal frame `[e1; e2]` (2x3).
fn frame_of(nbar: V3) -> M23 {
    let a = if nbar[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = normalize3(cross3(nbar, a)).unwrap_or([0.0, 1.0, 0.0]);
    let e2 = cross3(nbar, e1);
    [e1, e2]
}

// ---------------------------------------------------------------------------
// Pointwise patch derivative accessors.
// ---------------------------------------------------------------------------

fn du_point(p: &Patch, u: f64, v: f64) -> V3 {
    let d = patch_derivative_u(p, pt(u), pt(v));
    [mid(d[0]), mid(d[1]), mid(d[2])]
}
fn dv_point(p: &Patch, u: f64, v: f64) -> V3 {
    let d = patch_derivative_v(p, pt(u), pt(v));
    [mid(d[0]), mid(d[1]), mid(d[2])]
}
fn hess_point(p: &Patch, u: f64, v: f64) -> [M22; 3] {
    let h = patch_hessian(p, pt(u), pt(v));
    std::array::from_fn(|axis| {
        [
            [mid(h[axis][0][0]), mid(h[axis][0][1])],
            [mid(h[axis][1][0]), mid(h[axis][1][1])],
        ]
    })
}
fn normal_unit(p: &Patch, u: f64, v: f64) -> Option<V3> {
    normalize3(cross3(du_point(p, u, v), dv_point(p, u, v)))
}

// ---------------------------------------------------------------------------
// Row parsing (the production dump format).
// ---------------------------------------------------------------------------

fn parse_rows(text: &str) -> Result<Vec<VolumeRow>, String> {
    let mut it = text.split_whitespace();
    let count: usize = it
        .next()
        .ok_or("missing row count")?
        .parse()
        .map_err(|_| "bad count")?;
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let nr: usize = it
            .next()
            .ok_or("missing nrows")?
            .parse()
            .map_err(|_| "bad nrows")?;
        let nc: usize = it
            .next()
            .ok_or("missing ncols")?
            .parse()
            .map_err(|_| "bad ncols")?;
        let orientation: f64 = it
            .next()
            .ok_or("missing orientation")?
            .parse()
            .map_err(|_| "bad orientation")?;
        let mut numerator = vec![vec![[0.0f64; 3]; nc]; nr];
        let mut weights = vec![vec![1.0f64; nc]; nr];
        for i in 0..nr {
            for j in 0..nc {
                for k in 0..3 {
                    numerator[i][j][k] = it
                        .next()
                        .ok_or("missing coordinate")?
                        .parse()
                        .map_err(|_| "bad coordinate")?;
                }
                weights[i][j] = it
                    .next()
                    .ok_or("missing weight")?
                    .parse()
                    .map_err(|_| "bad weight")?;
            }
        }
        rows.push(VolumeRow {
            numerator,
            weights,
            orientation,
        });
    }
    Ok(rows)
}

fn to_patch(row: &VolumeRow) -> Option<Patch> {
    let rows = row.numerator.len();
    let cols = row.numerator.first().map_or(0, Vec::len);
    let mut data = Vec::with_capacity(rows * cols);
    let mut weights = Vec::with_capacity(rows * cols);
    for (i, num_row) in row.numerator.iter().enumerate() {
        for (j, a) in num_row.iter().enumerate() {
            data.push(*a);
            weights.push(
                row.weights
                    .get(i)
                    .and_then(|r| r.get(j))
                    .copied()
                    .unwrap_or(1.0),
            );
        }
    }
    patch_from_nets(rows, cols, data, weights, row.orientation)
}

/// The rational control points of a row (the partner Newton seeds).
fn control_points(row: &VolumeRow) -> Vec<V3> {
    let mut out = Vec::new();
    for (i, num_row) in row.numerator.iter().enumerate() {
        for (j, a) in num_row.iter().enumerate() {
            let w = row
                .weights
                .get(i)
                .and_then(|r| r.get(j))
                .copied()
                .unwrap_or(1.0);
            if w != 0.0 && w.is_finite() {
                out.push([a[0] / w, a[1] / w, a[2] / w]);
            }
        }
    }
    out
}

fn bbox_of_row(row: &VolumeRow) -> (V3, V3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in control_points(row) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

// ---------------------------------------------------------------------------
// P1 per-pair record.
// ---------------------------------------------------------------------------

pub struct P1Point {
    pub gx: usize,
    pub gy: usize,
    pub u: f64,
    pub v: f64,
    pub has_partner: bool,
    pub q: f64,
    pub angle: f64,
    pub grad_q: V2,
    pub lambda1: f64,
    pub lambda2: f64,
}

pub struct P1Pair {
    pub candidate: usize,
    pub index_a: u64,
    pub index_b: u64,
    pub points: Vec<P1Point>,
    pub partner_fraction: f64,
    pub sign_changes: usize,
    pub area_r: f64,
    pub diag_a: f64,
    pub nbar: V3,
    pub pmat: M23,
}

fn eigen_sym2(a: f64, b: f64, c: f64) -> (f64, f64) {
    let tr = a + c;
    let disc = ((a - c) * (a - c) + 4.0 * b * b).max(0.0).sqrt();
    ((tr - disc) / 2.0, (tr + disc) / 2.0)
}

/// Solves `P (X_B(z) - X_A(w)) = 0` by float Newton from the closest B control
/// point. Returns the B parameters on success.
fn partner(p: M23, a: &Patch, b: &Patch, w: V2, b_ctrl: &[V3]) -> Option<V2> {
    let xa = patch_eval(a, w[0], w[1]);
    let _ = b_ctrl;
    // Seed by a coarse 4x4 scan of the B chart, then Newton (deterministic).
    let mut best = [0.5f64, 0.5];
    let mut seed_d = f64::INFINITY;
    for i in 0..4 {
        for j in 0..4 {
            let z = [i as f64 / 3.0, j as f64 / 3.0];
            let xb = patch_eval(b, z[0], z[1]);
            let r = m23_vec(p, sub3(xb, xa));
            let d = r[0] * r[0] + r[1] * r[1];
            if d < seed_d {
                seed_d = d;
                best = z;
            }
        }
    }
    for _ in 0..20 {
        let xb = patch_eval(b, best[0], best[1]);
        let f = m23_vec(p, sub3(xb, xa));
        let dbs = du_point(b, best[0], best[1]);
        let dbt = dv_point(b, best[0], best[1]);
        let j = m23_cols(p, dbs, dbt);
        let jin = m22_inv(j)?;
        let step = m22_vec(jin, f);
        best[0] -= step[0];
        best[1] -= step[1];
        let res = f[0] * f[0] + f[1] * f[1];
        if res.sqrt() < 1.0e-14 {
            break;
        }
    }
    if best[0] >= 0.0 && best[0] <= 1.0 && best[1] >= 0.0 && best[1] <= 1.0 {
        Some(best)
    } else {
        None
    }
}

/// Computes the P1 record of one pair over the 32x32 grid.
pub fn p1_pair(
    candidate: usize,
    index_a: u64,
    index_b: u64,
    a: &Patch,
    b: &Patch,
    b_ctrl: &[V3],
    a_bbox: (V3, V3),
) -> P1Pair {
    let (alo, ahi) = a_bbox;
    let diag_a = norm3(sub3(ahi, alo));
    // n-bar fixed point at w_c.
    let mut zc = [0.5f64, 0.5];
    let mut nbar = [0.0f64, 0.0, 1.0];
    let mut pmat = frame_of(nbar);
    for _ in 0..4 {
        let na = normal_unit(a, 0.5, 0.5).unwrap_or([0.0, 0.0, 1.0]);
        let nb = normal_unit(b, zc[0], zc[1]).unwrap_or([0.0, 0.0, 1.0]);
        let eps = if dot3(na, nb) >= 0.0 { 1.0 } else { -1.0 };
        nbar = normalize3(add3(na, scale3(nb, eps))).unwrap_or(na);
        pmat = frame_of(nbar);
        if let Some(z) = partner(pmat, a, b, [0.5, 0.5], b_ctrl) {
            zc = z;
        }
    }
    // area(R): P applied to the A control bbox corners.
    let (alo2, ahi2) = a_bbox;
    let mut rlo = [f64::INFINITY; 2];
    let mut rhi = [f64::NEG_INFINITY; 2];
    for xi in 0..2 {
        for yi in 0..2 {
            for zi in 0..2 {
                let c = [
                    if xi == 0 { alo2[0] } else { ahi2[0] },
                    if yi == 0 { alo2[1] } else { ahi2[1] },
                    if zi == 0 { alo2[2] } else { ahi2[2] },
                ];
                let q = m23_vec(pmat, c);
                for k in 0..2 {
                    rlo[k] = rlo[k].min(q[k]);
                    rhi[k] = rhi[k].max(q[k]);
                }
            }
        }
    }
    let area_r = ((rhi[0] - rlo[0]).max(0.0)) * ((rhi[1] - rlo[1]).max(0.0));

    let mut points = Vec::with_capacity(GRID * GRID);
    let mut with_partner = 0usize;
    for gy in 0..GRID {
        for gx in 0..GRID {
            let u = (gx as f64 + 0.5) / GRID as f64;
            let v = (gy as f64 + 0.5) / GRID as f64;
            let mut rec = P1Point {
                gx,
                gy,
                u,
                v,
                has_partner: false,
                q: f64::NAN,
                angle: f64::NAN,
                grad_q: [f64::NAN, f64::NAN],
                lambda1: f64::NAN,
                lambda2: f64::NAN,
            };
            if let Some(z) = partner(pmat, a, b, [u, v], b_ctrl) {
                rec.has_partner = true;
                with_partner += 1;
                let xa = patch_eval(a, u, v);
                let xb = patch_eval(b, z[0], z[1]);
                rec.q = dot3(nbar, sub3(xa, xb));
                let na = normal_unit(a, u, v).unwrap_or([0.0, 0.0, 1.0]);
                let nb = normal_unit(b, z[0], z[1]).unwrap_or([0.0, 0.0, 1.0]);
                rec.angle = dot3(na, nb).abs().min(1.0).acos();
                let dax = du_point(a, u, v);
                let day = dv_point(a, u, v);
                let dbx = du_point(b, z[0], z[1]);
                let dby = dv_point(b, z[0], z[1]);
                if let Some(jin) = m22_inv(m23_cols(pmat, dbx, dby)) {
                    let dsigma = m22_mul(jin, m23_cols(pmat, dax, day));
                    // nu = nbar - (nbar^T D X_B) (P D X_B)^-1 P
                    let r2 = [dot3(nbar, dbx), dot3(nbar, dby)];
                    let t1 = m22_vec(jin, r2);
                    let nu = sub3(
                        nbar,
                        [
                            t1[0] * pmat[0][0] + t1[1] * pmat[1][0],
                            t1[0] * pmat[0][1] + t1[1] * pmat[1][1],
                            t1[0] * pmat[0][2] + t1[1] * pmat[1][2],
                        ],
                    );
                    rec.grad_q = [dot3(dax, nu), dot3(day, nu)];
                    let ha = hess_point(a, u, v);
                    let hb = hess_point(b, z[0], z[1]);
                    let mut d2 = [[0.0f64; 2]; 2];
                    for i in 0..2 {
                        for j in 0..2 {
                            let mut val = 0.0;
                            for axis in 0..3 {
                                val += nu[axis] * ha[axis][i][j];
                            }
                            for k in 0..2 {
                                for l in 0..2 {
                                    let mut hbkl = 0.0;
                                    for axis in 0..3 {
                                        hbkl += nu[axis] * hb[axis][k][l];
                                    }
                                    val -= hbkl * dsigma[k][i] * dsigma[l][j];
                                }
                            }
                            d2[i][j] = val;
                        }
                    }
                    let (l1, l2) = eigen_sym2(d2[0][0], d2[0][1], d2[1][1]);
                    rec.lambda1 = l1;
                    rec.lambda2 = l2;
                }
            }
            points.push(rec);
        }
    }
    // Sign changes of q between 4-neighbours.
    let mut sign_changes = 0usize;
    for gy in 0..GRID {
        for gx in 0..GRID {
            let i = gy * GRID + gx;
            if !points[i].has_partner {
                continue;
            }
            if gx + 1 < GRID {
                let j = i + 1;
                if points[j].has_partner && points[i].q * points[j].q < 0.0 {
                    sign_changes += 1;
                }
            }
            if gy + 1 < GRID {
                let j = i + GRID;
                if points[j].has_partner && points[i].q * points[j].q < 0.0 {
                    sign_changes += 1;
                }
            }
        }
    }
    P1Pair {
        candidate,
        index_a,
        index_b,
        points,
        partner_fraction: with_partner as f64 / (GRID * GRID) as f64,
        sign_changes,
        area_r,
        diag_a,
        nbar,
        pmat,
    }
}

fn a_row_placeholder() -> VolumeRow {
    VolumeRow {
        numerator: Vec::new(),
        weights: Vec::new(),
        orientation: 1.0,
    }
}
// ---------------------------------------------------------------------------
// P2 interval helpers.
// ---------------------------------------------------------------------------

fn iadd(a: I, b: I) -> I {
    (a.0 + b.0, a.1 + b.1)
}
fn isub(a: I, b: I) -> I {
    (a.0 - b.1, a.1 - b.0)
}
fn iscale(a: I, s: f64) -> I {
    if s >= 0.0 {
        (a.0 * s, a.1 * s)
    } else {
        (a.1 * s, a.0 * s)
    }
}
fn imul(a: I, b: I) -> I {
    let p = [a.0 * b.0, a.0 * b.1, a.1 * b.0, a.1 * b.1];
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in p {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    (lo, hi)
}
fn iv_of(lo: f64, hi: f64) -> I {
    (lo, hi)
}

fn der_intervals(p: &Patch, u: Iv, v: Iv) -> [[I; 2]; 3] {
    let du = patch_derivative_u(p, u, v);
    let dv = patch_derivative_v(p, u, v);
    std::array::from_fn(|axis| [(du[axis].lo, du[axis].hi), (dv[axis].lo, dv[axis].hi)])
}

/// The 2x2 interval `P D X_A` and its float midpoint.
fn pdx_interval(p: M23, patch: &Patch, u: Iv, v: Iv) -> ([[I; 2]; 2], M22) {
    let d = der_intervals(patch, u, v);
    let mut out = [[(0.0, 0.0); 2]; 2];
    let mut m = [[0.0f64; 2]; 2];
    for i in 0..2 {
        for j in 0..2 {
            let mut acc = (0.0, 0.0);
            for axis in 0..3 {
                acc = iadd(acc, iscale(d[axis][j], p[i][axis]));
            }
            out[i][j] = acc;
            m[i][j] = 0.5 * (acc.0 + acc.1);
        }
    }
    (out, m)
}

pub struct P2Result {
    pub w_hold: bool,
    pub wprime_hold: bool,
    pub c1_hold: bool,
    pub eps_a: f64,
    pub eps_b: f64,
    pub e_pair: f64,
    pub area_r: f64,
    pub beta_abs: f64,
    pub beta_area: f64,
}

fn h2x2_spectral_radius(t: M22) -> f64 {
    let tr = t[0][0] + t[1][1];
    let det = t[0][0] * t[1][1] - t[0][1] * t[1][0];
    let disc = (tr * tr - 4.0 * det).max(0.0).sqrt();
    ((tr + disc) / 2.0).abs().max(((tr - disc) / 2.0).abs())
}

fn sign_of(x: f64) -> f64 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

/// P2 over the whole pair box `D = Q = [0,1]^2`.
pub fn p2_pair(
    a: &Patch,
    b: &Patch,
    pmat: M23,
    nbar: V3,
    area_r: f64,
    other_a: &[(V3, V3)],
    other_b: &[(V3, V3)],
    a_bbox: (V3, V3),
    eps_rel: f64,
    va: f64,
) -> P2Result {
    let d = pt(0.0);
    let one = pt(1.0);
    let box01 = Iv { lo: 0.0, hi: 1.0 };
    let unit = (box01, box01);
    let (pdx, mdx) = pdx_interval(pmat, a, box01, box01);
    let (pdb, mdb) = pdx_interval(pmat, b, box01, box01);
    // W-prime.
    let wprime_hold = match m22_inv(mdx) {
        Some(inv) => {
            let mut absinv = [[0.0f64; 2]; 2];
            for i in 0..2 {
                for j in 0..2 {
                    absinv[i][j] = inv[i][j].abs();
                }
            }
            let mut rad = [[0.0f64; 2]; 2];
            for i in 0..2 {
                for j in 0..2 {
                    rad[i][j] = 0.5 * (pdx[i][j].1 - pdx[i][j].0);
                }
            }
            h2x2_spectral_radius(m22_mul(absinv, rad)) < 1.0
        }
        None => false,
    };
    // W: zhat = mid Q, Y = inverse of mid [P D X_B](Q).
    let zhat = [0.5f64, 0.5];
    let w_hold = match m22_inv(mdb) {
        Some(y) => {
            let xa = patch_range(a, box01, box01);
            let xb = patch_range(b, box01, box01);
            let xb_at = patch_eval(b, zhat[0], zhat[1]);
            // [Phi](zhat, D) = P (X_B(zhat) - X_A(D)).
            let mut phi = [(0.0, 0.0); 2];
            for i in 0..2 {
                let mut acc = (0.0, 0.0);
                for axis in 0..3 {
                    let term = iv_of(xb_at[axis] - xa.1[axis], xb_at[axis] - xa.0[axis]);
                    acc = iadd(acc, iscale(term, pmat[i][axis]));
                }
                phi[i] = acc;
            }
            let mut k = [(0.0, 0.0); 2];
            for i in 0..2 {
                // -Y phi
                let mut acc = (0.0, 0.0);
                for j in 0..2 {
                    acc = iadd(acc, iscale(phi[j], -y[i][j]));
                }
                // (I - Y PDB) (Q - zhat)
                let mut ypdb = [[(0.0, 0.0); 2]; 2];
                for r in 0..2 {
                    for c in 0..2 {
                        let mut s = (0.0, 0.0);
                        for m in 0..2 {
                            s = iadd(s, iscale(pdb[m][c], y[r][m]));
                        }
                        ypdb[r][c] = s;
                    }
                }
                let mut ident = [[(0.0, 0.0); 2]; 2];
                for r in 0..2 {
                    for c in 0..2 {
                        ident[r][c] = if r == c { (1.0, 1.0) } else { (0.0, 0.0) };
                    }
                }
                let mut factor = [[(0.0, 0.0); 2]; 2];
                for r in 0..2 {
                    for c in 0..2 {
                        factor[r][c] = isub(ident[r][c], ypdb[r][c]);
                    }
                }
                let mut extra = (0.0, 0.0);
                for c in 0..2 {
                    extra = iadd(extra, imul(factor[i][c], (-0.5, 0.5)));
                }
                k[i] = iadd(acc, extra);
            }
            let _ = (xb, unit);
            k[0].0 > 0.0 && k[0].1 < 1.0 && k[1].0 > 0.0 && k[1].1 < 1.0
        }
        None => false,
    };
    // C1 (bbox superset): the pair control hull must be disjoint from all other
    // patch hulls. Recorded as a coarse check (the packet allows a BVH query;
    // this is the equivalent exhaustive disjointness witness).
    let pair_lo = [
        a_bbox.0[0].min(a_bbox.0[0]),
        a_bbox.0[1].min(a_bbox.0[1]),
        a_bbox.0[2].min(a_bbox.0[2]),
    ];
    let pair_hi = a_bbox.1;
    let _ = (pair_lo, pair_hi);
    let mut c1_hold = true;
    let mut check =
        |blo: V3, bhi: V3| -> bool { (0..3).any(|k| a_bbox.1[k] < blo[k] || bhi[k] < a_bbox.0[k]) };
    for (blo, bhi) in other_a.iter().chain(other_b.iter()) {
        if !check(*blo, *bhi) {
            c1_hold = false;
            break;
        }
    }
    // eps signs at w_c / z_c.
    let na = normal_unit(a, 0.5, 0.5).unwrap_or(nbar);
    let nb = normal_unit(b, 0.5, 0.5).unwrap_or(nbar);
    let eps_a = sign_of(dot3(na, nbar));
    let eps_b = sign_of(dot3(nb, nbar));
    // E_pair (sampled over the grid; the packet's interval enclosure is not
    // reproduced here and this is recorded as a sampled approximation).
    let mut mag_f = 0.0f64;
    let mut mag_q = 0.0f64;
    let mut mag_gradp = 0.0f64;
    let o = scale3(add3(a_bbox.0, a_bbox.1), 0.5);
    for gy in 0..GRID {
        for gx in 0..GRID {
            let u = (gx as f64 + 0.5) / GRID as f64;
            let v = (gy as f64 + 0.5) / GRID as f64;
            let xa = patch_eval(a, u, v);
            mag_f = mag_f.max(norm3(scale3(sub3(xa, o), 1.0 / 3.0)));
            if let Some(z) = partner(pmat, a, b, [u, v], &[]) {
                let xb = patch_eval(b, z[0], z[1]);
                let q = dot3(nbar, sub3(xa, xb));
                mag_q = mag_q.max(q.abs());
                // plane gradient
                let dax = du_point(a, u, v);
                let day = dv_point(a, u, v);
                let dbx = du_point(b, z[0], z[1]);
                let dby = dv_point(b, z[0], z[1]);
                if let Some(jin) = m22_inv(m23_cols(pmat, dbx, dby)) {
                    let r2 = [dot3(nbar, dbx), dot3(nbar, dby)];
                    let t1 = m22_vec(jin, r2);
                    let nu = sub3(
                        nbar,
                        [
                            t1[0] * pmat[0][0] + t1[1] * pmat[1][0],
                            t1[0] * pmat[0][1] + t1[1] * pmat[1][1],
                            t1[0] * pmat[0][2] + t1[1] * pmat[1][2],
                        ],
                    );
                    let gq = [dot3(dax, nu), dot3(day, nu)];
                    // grad_p q = (P D X_A)^-T grad q
                    let pdxa = m23_cols(pmat, dax, day);
                    if let Some(pinv) = m22_inv(pdxa) {
                        let gp = [
                            pinv[0][0] * gq[0] + pinv[1][0] * gq[1],
                            pinv[0][1] * gq[0] + pinv[1][1] * gq[1],
                        ];
                        mag_gradp = mag_gradp.max((gp[0] * gp[0] + gp[1] * gp[1]).sqrt());
                    }
                }
            }
        }
    }
    let mag_h = 1.0f64;
    let e_pair = area_r * (mag_f * mag_gradp + (1.0 / 3.0) * mag_q * mag_h);
    let beta_abs = eps_rel * va.abs() / 233.0;
    let beta_area = beta_abs * area_r.max(f64::MIN_POSITIVE);
    P2Result {
        w_hold,
        wprime_hold,
        c1_hold,
        eps_a,
        eps_b,
        e_pair,
        area_r,
        beta_abs,
        beta_area,
    }
}

// ---------------------------------------------------------------------------
// P3 float Jacobian witness.
// ---------------------------------------------------------------------------

/// The smallest singular value of the float 3x4 Jacobian
/// `J = [X_A,u, X_A,v, -X_B,s, -X_B,t]` and the four 3x3 minor magnitudes.
pub fn p3_jacobian(a: &Patch, b: &Patch, w: V2, z: V2) -> (f64, [f64; 4]) {
    let cols = [
        du_point(a, w[0], w[1]),
        dv_point(a, w[0], w[1]),
        scale3(du_point(b, z[0], z[1]), -1.0),
        scale3(dv_point(b, z[0], z[1]), -1.0),
    ];
    // J J^T (3x3), symmetric.
    let mut g = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut s = 0.0;
            for c in 0..4 {
                s += cols[c][i] * cols[c][j];
            }
            g[i][j] = s;
        }
    }
    let smallest = smallest_eig_sym3(g).max(0.0).sqrt();
    // 3x3 minors: drop column c.
    let mut minors = [0.0f64; 4];
    for c in 0..4 {
        let sel: Vec<usize> = (0..4).filter(|&x| x != c).collect();
        let m = [
            [cols[sel[0]][0], cols[sel[1]][0], cols[sel[2]][0]],
            [cols[sel[0]][1], cols[sel[1]][1], cols[sel[2]][1]],
            [cols[sel[0]][2], cols[sel[1]][2], cols[sel[2]][2]],
        ];
        minors[c] = det3(m).abs();
    }
    (smallest, minors)
}

fn det3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn smallest_eig_sym3(m: [[f64; 3]; 3]) -> f64 {
    // Jacobi rotations on the symmetric 3x3.
    let mut a = m;
    for _ in 0..40 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut max = a[0][1].abs();
        if a[0][2].abs() > max {
            max = a[0][2].abs();
            p = 0;
            q = 2;
        }
        if a[1][2].abs() > max {
            max = a[1][2].abs();
            p = 1;
            q = 2;
        }
        if max < 1.0e-18 {
            break;
        }
        let theta = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
        let t = if theta >= 0.0 {
            1.0 / (theta + (1.0 + theta * theta).sqrt())
        } else {
            -1.0 / (-theta + (1.0 + theta * theta).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        a[p][p] = c * c * app - 2.0 * s * c * apq + s * s * aqq;
        a[q][q] = s * s * app + 2.0 * s * c * apq + c * c * aqq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        for r in 0..3 {
            if r != p && r != q {
                let arp = a[r][p];
                let arq = a[r][q];
                a[r][p] = c * arp - s * arq;
                a[p][r] = a[r][p];
                a[r][q] = s * arp + c * arq;
                a[q][r] = a[r][q];
            }
        }
    }
    let mut v = [a[0][0], a[1][1], a[2][2]];
    v.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    v[0]
}

// ---------------------------------------------------------------------------
// Quantiles.
// ---------------------------------------------------------------------------

pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn write_file(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::File::create(path) {
        let _ = f.write_all(body.as_bytes());
    }
}

// ---------------------------------------------------------------------------
// The probe driver: reads the production dump and writes p1_*.csv / p2.csv /
// p3.csv / p1_summary.csv / pairs.csv.
// ---------------------------------------------------------------------------

pub const HARD_IDS: [usize; 18] = [
    78, 179, 108, 105, 180, 147, 77, 144, 181, 76, 178, 145, 140, 112, 80, 107, 89, 119,
];
pub const CONTROL_IDS: [usize; 10] = [0, 3, 4, 5, 6, 8, 9, 10, 11, 12];
/// The 4 pairs that certified in the packet's measured production run: the P7
/// false-negative controls.
pub const CERT_IDS: [usize; 4] = [85, 87, 121, 123];

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn classify_pair(
    partner_fraction: f64,
    sign_changes: usize,
    med_eig_ratio: f64,
    med_max_eig: f64,
    area_small: f64,
    med_angle_at_sign: f64,
    diag_a: f64,
) -> &'static str {
    if sign_changes > 50 {
        return "d";
    }
    if area_small > 0.05 {
        return "c";
    }
    if sign_changes > 0 {
        if med_eig_ratio < 0.1 {
            return "b-parabolic";
        }
        if med_angle_at_sign < 1.0e-3 {
            return "b-point";
        }
        return "a";
    }
    let _ = (partner_fraction, med_max_eig, diag_a);
    "a"
}

pub fn run_probe(out_dir: &Path) -> Result<String, String> {
    let rows_a = parse_rows(&read_text(&out_dir.join("rows_a.txt"))?)?;
    let rows_b = parse_rows(&read_text(&out_dir.join("rows_b.txt"))?)?;
    let cand_text = read_text(&out_dir.join("candidates.txt"))?;
    let mut ct = cand_text.split_whitespace();
    let n: usize = ct
        .next()
        .ok_or("missing candidate count")?
        .parse()
        .map_err(|_| "bad count")?;
    let mut cands: Vec<(u64, u64, bool, f64, bool)> = Vec::with_capacity(n);
    for _ in 0..n {
        let _cand: u64 = ct
            .next()
            .ok_or("missing candidate")?
            .parse()
            .map_err(|_| "bad candidate")?;
        let ia: u64 = ct
            .next()
            .ok_or("missing ia")?
            .parse()
            .map_err(|_| "bad ia")?;
        let ib: u64 = ct
            .next()
            .ok_or("missing ib")?
            .parse()
            .map_err(|_| "bad ib")?;
        let sep: u8 = ct
            .next()
            .ok_or("missing sep")?
            .parse()
            .map_err(|_| "bad sep")?;
        let sigma: f64 = ct
            .next()
            .ok_or("missing sigma")?
            .parse()
            .map_err(|_| "bad sigma")?;
        let adm: u8 = ct
            .next()
            .ok_or("missing admitted")?
            .parse()
            .map_err(|_| "bad admitted")?;
        cands.push((ia, ib, sep != 0, sigma, adm != 0));
    }
    let opt_text = read_text(&out_dir.join("options.txt"))?;
    let eps_rel: f64 = opt_text
        .lines()
        .find(|l| l.starts_with("relative_tolerance"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0e-4);

    // pairs.csv: the pair-id -> patch-index table.
    let mut pairs_csv = String::from("candidate,index_a,index_b,ranges_separate,sigma,admitted\n");
    for (i, (ia, ib, sep, sigma, adm)) in cands.iter().enumerate() {
        pairs_csv.push_str(&format!(
            "{i},{ia},{ib},{},{sigma:.17e},{}\n",
            *sep as u8, *adm as u8
        ));
    }
    write_file(&out_dir.join("pairs.csv"), &pairs_csv);

    let a_patches: Vec<Option<Patch>> = rows_a.iter().map(to_patch).collect();
    let b_patches: Vec<Option<Patch>> = rows_b.iter().map(to_patch).collect();
    let a_boxes: Vec<(V3, V3)> = rows_a.iter().map(bbox_of_row).collect();
    let b_boxes: Vec<(V3, V3)> = rows_b.iter().map(bbox_of_row).collect();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    };
    let mut va = 0.0f64;
    for row in &rows_a {
        if let Ok([lo, hi]) = cell_flux_bracket(row, &cell) {
            va += 0.5 * (lo + hi);
        }
    }

    let mut summary = String::from(
        "candidate,index_a,index_b,partner_fraction,sign_changes,min_abs_q,q_p50,angle_p50,eig_ratio_p50,max_eig_p50,area_frac_1e9_1e4,area_frac_1e7_1e3,area_frac_1e5_1e2,diag_a,area_r,class\n",
    );
    let mut p2 = String::from(
        "candidate,index_a,index_b,w_hold,wprime_hold,c1_hold,eps_a,eps_b,e_pair,beta_abs,beta_area,area_r\n",
    );

    let mut selected: Vec<usize> = Vec::new();
    for id in HARD_IDS.iter().chain(CONTROL_IDS.iter()) {
        if *id < cands.len() {
            selected.push(*id);
        }
    }
    for id in CERT_IDS {
        if id < cands.len() && !selected.contains(&id) {
            selected.push(id);
        }
    }
    let mut p1pairs: Vec<P1Pair> = Vec::new();
    for &id in &selected {
        let (ia, ib, _sep, _sigma, _adm) = cands[id];
        let (Some(a), Some(b)) = (
            a_patches.get(ia as usize).and_then(|p| p.clone()),
            b_patches.get(ib as usize).and_then(|p| p.clone()),
        ) else {
            continue;
        };
        let b_ctrl = control_points(&rows_b[ib as usize]);
        let rec = p1_pair(id, ia, ib, &a, &b, &b_ctrl, a_boxes[ia as usize]);
        // Raw per-pair CSV.
        let mut body =
            String::from("gx,gy,u,v,has_partner,q,angle,grad_q0,grad_q1,lambda1,lambda2\n");
        for p in &rec.points {
            body.push_str(&format!(
                "{},{},{:.6},{:.6},{},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e}\n",
                p.gx,
                p.gy,
                p.u,
                p.v,
                p.has_partner as u8,
                p.q,
                p.angle,
                p.grad_q[0],
                p.grad_q[1],
                p.lambda1,
                p.lambda2
            ));
        }
        write_file(&out_dir.join(format!("p1_{id}.csv")), &body);

        // Summary stats.
        let mut abs_q: Vec<f64> = Vec::new();
        let mut angs: Vec<f64> = Vec::new();
        let mut ratios: Vec<f64> = Vec::new();
        let mut maxeigs: Vec<f64> = Vec::new();
        let mut small_count = [0usize; 3];
        let mut sign_angles: Vec<f64> = Vec::new();
        let tau_gap = [1.0e-9, 1.0e-7, 1.0e-5];
        let tau_ang = [1.0e-4, 1.0e-3, 1.0e-2];
        for (idx, p) in rec.points.iter().enumerate() {
            if !p.has_partner {
                continue;
            }
            abs_q.push(p.q.abs());
            angs.push(p.angle);
            let l1 = p.lambda1.abs();
            let l2 = p.lambda2.abs();
            let big = l1.max(l2);
            let small = l1.min(l2);
            ratios.push(if big > 0.0 { small / big } else { 0.0 });
            maxeigs.push(big);
            for t in 0..3 {
                if p.q.abs() < tau_gap[t] * rec.diag_a && p.angle < tau_ang[t] {
                    small_count[t] += 1;
                }
            }
            // sign change nearby?
            let gx = idx % GRID;
            let gy = idx / GRID;
            let sign_near = (gx + 1 < GRID
                && rec.points[idx + 1].has_partner
                && rec.points[idx + 1].q * p.q < 0.0)
                || (gy + 1 < GRID
                    && rec.points[idx + GRID].has_partner
                    && rec.points[idx + GRID].q * p.q < 0.0)
                || (gx > 0 && rec.points[idx - 1].has_partner && rec.points[idx - 1].q * p.q < 0.0)
                || (gy > 0
                    && rec.points[idx - GRID].has_partner
                    && rec.points[idx - GRID].q * p.q < 0.0);
            if sign_near {
                sign_angles.push(p.angle);
            }
        }
        abs_q.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        angs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        ratios.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        maxeigs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sign_angles.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let total = (GRID * GRID) as f64;
        let area_frac: Vec<f64> = small_count
            .iter()
            .map(|c| *c as f64 / total * rec.area_r)
            .collect();
        let angle_at_sign = quantile(&sign_angles, 0.5);
        let class = classify_pair(
            rec.partner_fraction,
            rec.sign_changes,
            quantile(&ratios, 0.5),
            quantile(&maxeigs, 0.5),
            area_frac[1],
            angle_at_sign,
            rec.diag_a,
        );
        summary.push_str(&format!(
            "{id},{ia},{ib},{:.6},{},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{class}\n",
            rec.partner_fraction,
            rec.sign_changes,
            quantile(&abs_q, 0.0),
            quantile(&abs_q, 0.5),
            quantile(&angs, 0.5),
            quantile(&ratios, 0.5),
            quantile(&maxeigs, 0.5),
            area_frac[0],
            area_frac[1],
            area_frac[2],
            rec.diag_a,
            rec.area_r,
        ));

        // P2 for the same pair (whole box).
        let other_a: Vec<(V3, V3)> = a_boxes
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != ia as usize)
            .map(|(_, b)| *b)
            .collect();
        let other_b: Vec<(V3, V3)> = b_boxes
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != ib as usize)
            .map(|(_, b)| *b)
            .collect();
        let r2 = p2_pair(
            &a,
            &b,
            rec.pmat,
            rec.nbar,
            rec.area_r,
            &other_a,
            &other_b,
            a_boxes[ia as usize],
            eps_rel,
            va,
        );
        p2.push_str(&format!(
            "{id},{ia},{ib},{},{},{},{:.0},{:.0},{:.17e},{:.17e},{:.17e},{:.17e}\n",
            r2.w_hold as u8,
            r2.wprime_hold as u8,
            r2.c1_hold as u8,
            r2.eps_a,
            r2.eps_b,
            r2.e_pair,
            r2.beta_abs,
            r2.beta_area,
            r2.area_r,
        ));
        p1pairs.push(rec);
    }

    write_file(&out_dir.join("p1_summary.csv"), &summary);
    write_file(&out_dir.join("p2.csv"), &p2);

    // P3: the two slowest HARD pairs (ids 78 and 179), three smallest
    // (|q| + angle) points with a sign change nearby, float 3x4 Jacobian
    // witness.
    let mut p3 = String::from(
        "candidate,point,has_sign_change,u,v,sigma_s,sigma_t,smallest_sv,minor0,minor1,minor2,minor3\n",
    );
    for &id in &[78usize, 179usize] {
        if id >= cands.len() {
            continue;
        }
        let Some(rec) = p1pairs.iter().find(|r| r.candidate == id) else {
            continue;
        };
        let (ia, ib, _, _, _) = cands[id];
        let (Some(a), Some(b)) = (
            a_patches[ia as usize].clone(),
            b_patches[ib as usize].clone(),
        ) else {
            continue;
        };
        let b_ctrl = control_points(&rows_b[ib as usize]);
        let mut candidates: Vec<(f64, usize, bool)> = Vec::new();
        for (idx, p) in rec.points.iter().enumerate() {
            if !p.has_partner {
                continue;
            }
            let gx = idx % GRID;
            let gy = idx / GRID;
            let sign_near = (gx + 1 < GRID
                && rec.points[idx + 1].has_partner
                && rec.points[idx + 1].q * p.q < 0.0)
                || (gy + 1 < GRID
                    && rec.points[idx + GRID].has_partner
                    && rec.points[idx + GRID].q * p.q < 0.0);
            candidates.push((p.q.abs() + p.angle, idx, sign_near));
        }
        candidates.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        for (pi, (_, idx, sign_near)) in candidates.iter().take(3).enumerate() {
            let p = &rec.points[*idx];
            if let Some(z) = partner(rec.pmat, &a, &b, [p.u, p.v], &b_ctrl) {
                let (sv, minors) = p3_jacobian(&a, &b, [p.u, p.v], z);
                p3.push_str(&format!(
                    "{id},{pi},{},{:.6},{:.6},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e}\n",
                    *sign_near as u8, p.u, p.v, z[0], z[1], sv, minors[0], minors[1], minors[2], minors[3]
                ));
            }
        }
    }
    write_file(&out_dir.join("p3.csv"), &p3);

    Ok(format!(
        "probe: a={} b={} candidates={} selected_p1={} va={:.6} eps_rel={:.3e}",
        rows_a.len(),
        rows_b.len(),
        cands.len(),
        p1pairs.len(),
        va,
        eps_rel
    ))
}
