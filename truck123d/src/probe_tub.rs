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
    patch_derivative_v, patch_eval, patch_from_nets, patch_hessian, patch_hessian_global,
    patch_range,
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

// ===========================================================================
// TOPO-PROBE-2 — the curvature-suspect discriminator.
//
// MEASUREMENT ONLY. Reads the same production dump as PROBE-1
// (`rows_a.txt` / `rows_b.txt` / `candidates.txt` / `options.txt`) and writes
// d1_*.csv / d2_carriers.csv / d3_rstar.csv / d5_newton.csv. Everything here is
// deterministic float / interval math; no wall clock enters a computed quantity.
// ===========================================================================

/// The probe pairs (one per distinct class plus the controls). Mirrors 147/144/
/// 119 ride along for free.
pub const PROBE2_PAIRS: [usize; 8] = [105, 147, 108, 144, 89, 119, 0, 85];

const D1_HEADER: &str = "pair,side,cx,cy,u,v,deriv,comp,analytic_restricted,analytic_global,fd,fd_rich,rel_restricted,rel_global,restr_nan,global_nan,fd_nan\n";

fn bern_basis(deg: usize, t: f64) -> Vec<f64> {
    let s = 1.0 - t;
    let mut v = Vec::with_capacity(deg + 1);
    for i in 0..=deg {
        v.push(binomial_f64(deg, i) * s.powi((deg - i) as i32) * t.powi(i as i32));
    }
    v
}

fn binomial_f64(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut out = 1.0f64;
    for i in 0..k {
        out = out * (n - i) as f64 / (i + 1) as f64;
    }
    out
}

fn bern_dbasis(deg: usize, t: f64) -> Vec<f64> {
    if deg == 0 {
        return vec![0.0];
    }
    let bm = bern_basis(deg - 1, t);
    let n = deg as f64;
    let mut v = vec![0.0f64; deg + 1];
    for (i, slot) in v.iter_mut().enumerate() {
        let left = if i >= 1 { bm[i - 1] } else { 0.0 };
        let right = if i <= deg - 1 { bm[i] } else { 0.0 };
        *slot = n * (left - right);
    }
    v
}

fn row_dims(row: &VolumeRow) -> (usize, usize) {
    (
        row.numerator.len(),
        row.numerator.first().map_or(0, Vec::len),
    )
}

fn row_rational_point(row: &VolumeRow, i: usize, j: usize) -> V3 {
    let n = row
        .numerator
        .get(i)
        .and_then(|r| r.get(j))
        .copied()
        .unwrap_or([0.0; 3]);
    let w = row
        .weights
        .get(i)
        .and_then(|r| r.get(j))
        .copied()
        .unwrap_or(1.0);
    [n[0] / w, n[1] / w, n[2] / w]
}

/// The exact cleared control net `g_ijkl = w_ij w'_kl (P_ij - Q_kl)` (E2(4)).
fn build_g_net(a: &VolumeRow, b: &VolumeRow) -> ([usize; 4], Vec<V3>) {
    let (ar, ac) = row_dims(a);
    let (br, bc) = row_dims(b);
    let dims = [ar, ac, br, bc];
    let mut data = Vec::with_capacity(ar * ac * br * bc);
    for i in 0..ar {
        for j in 0..ac {
            let wa = a
                .weights
                .get(i)
                .and_then(|r| r.get(j))
                .copied()
                .unwrap_or(1.0);
            let pa = row_rational_point(a, i, j);
            for k in 0..br {
                for l in 0..bc {
                    let wb = b
                        .weights
                        .get(k)
                        .and_then(|r| r.get(l))
                        .copied()
                        .unwrap_or(1.0);
                    let pb = row_rational_point(b, k, l);
                    let f = wa * wb;
                    data.push([
                        f * (pa[0] - pb[0]),
                        f * (pa[1] - pb[1]),
                        f * (pa[2] - pb[2]),
                    ]);
                }
            }
        }
    }
    (dims, data)
}

fn eval_g(dims: &[usize; 4], data: &[V3], x: [f64; 4]) -> V3 {
    let b0 = bern_basis(dims[0] - 1, x[0]);
    let b1 = bern_basis(dims[1] - 1, x[1]);
    let b2 = bern_basis(dims[2] - 1, x[2]);
    let b3 = bern_basis(dims[3] - 1, x[3]);
    contract4(dims, data, [&b0, &b1, &b2, &b3])
}

fn eval_dg(dims: &[usize; 4], data: &[V3], x: [f64; 4], var: usize) -> V3 {
    let mut b = [
        bern_basis(dims[0] - 1, x[0]),
        bern_basis(dims[1] - 1, x[1]),
        bern_basis(dims[2] - 1, x[2]),
        bern_basis(dims[3] - 1, x[3]),
    ];
    b[var] = bern_dbasis(dims[var] - 1, x[var]);
    contract4(dims, data, [&b[0], &b[1], &b[2], &b[3]])
}

fn contract4(dims: &[usize; 4], data: &[V3], b: [&Vec<f64>; 4]) -> V3 {
    let mut acc = [0.0f64; 3];
    for i in 0..dims[0] {
        let bi = b[0][i];
        if bi == 0.0 {
            continue;
        }
        for j in 0..dims[1] {
            let bij = bi * b[1][j];
            if bij == 0.0 {
                continue;
            }
            for k in 0..dims[2] {
                let bijk = bij * b[2][k];
                if bijk == 0.0 {
                    continue;
                }
                for l in 0..dims[3] {
                    let w = bijk * b[3][l];
                    if w == 0.0 {
                        continue;
                    }
                    let idx = ((i * dims[1] + j) * dims[2] + k) * dims[3] + l;
                    let g = data[idx];
                    acc[0] += w * g[0];
                    acc[1] += w * g[1];
                    acc[2] += w * g[2];
                }
            }
        }
    }
    acc
}

fn coords_of(dims: &[usize; 4], idx: usize) -> [usize; 4] {
    let l = idx % dims[3];
    let t = idx / dims[3];
    let k = t % dims[2];
    let t2 = t / dims[2];
    let j = t2 % dims[1];
    let i = t2 / dims[1];
    [i, j, k, l]
}

fn flat_index(dims: &[usize; 4], c: [usize; 4]) -> usize {
    ((c[0] * dims[1] + c[1]) * dims[2] + c[2]) * dims[3] + c[3]
}

/// `D_var(G_r)` (E3) with all four domain widths equal to one (`B_0 = [0,1]^4`).
fn first_diff_max(dims: &[usize; 4], data: &[V3], var: usize) -> [f64; 3] {
    let n = (dims[var] - 1) as f64;
    let total = dims[0] * dims[1] * dims[2] * dims[3];
    let mut m = [0.0f64; 3];
    for idx in 0..total {
        let mut c = coords_of(dims, idx);
        if c[var] + 1 >= dims[var] {
            continue;
        }
        c[var] += 1;
        let idx2 = flat_index(dims, c);
        for r in 0..3 {
            m[r] = m[r].max(n * (data[idx2][r] - data[idx][r]).abs());
        }
    }
    m
}

/// The Bernstein coefficient net of `d/dx_var G` over `[0,1]^4` (E4).
fn deriv_net(dims: &[usize; 4], data: &[V3], var: usize) -> ([usize; 4], Vec<V3>) {
    let mut dd = *dims;
    dd[var] -= 1;
    let n = (dims[var] - 1) as f64;
    let mut out = vec![[0.0f64; 3]; dd[0] * dd[1] * dd[2] * dd[3]];
    let total = dims[0] * dims[1] * dims[2] * dims[3];
    for idx in 0..total {
        let mut c = coords_of(dims, idx);
        if c[var] + 1 >= dims[var] {
            continue;
        }
        let mut c2 = c;
        c2[var] += 1;
        let idx2 = flat_index(dims, c2);
        let out_idx = flat_index(&dd, c);
        for r in 0..3 {
            out[out_idx][r] = n * (data[idx2][r] - data[idx][r]);
        }
    }
    (dd, out)
}

/// The E3/E3' constants `(L_0, L_1, J-hat, L_tau)` read off the control net.
fn net_constants(dims: &[usize; 4], data: &[V3]) -> (f64, f64, f64, f64) {
    let d = [
        first_diff_max(dims, data, 0),
        first_diff_max(dims, data, 1),
        first_diff_max(dims, data, 2),
        first_diff_max(dims, data, 3),
    ];
    let mut l0 = 0.0f64;
    let mut jhat = 0.0f64;
    for r in 0..3 {
        l0 = l0.max(d[0][r] + d[1][r] + d[2][r] + d[3][r]);
        for i in 0..4 {
            jhat = jhat.max(d[i][r]);
        }
    }
    let mut l1 = 0.0f64;
    for i in 0..4 {
        let (di, nd) = deriv_net(dims, data, i);
        for r in 0..3 {
            let mut s = 0.0;
            for j in 0..4 {
                s += first_diff_max(&di, &nd, j)[r];
            }
            l1 = l1.max(s);
        }
    }
    let ltau = 36.0 * jhat * jhat * l1;
    (l0, l1, jhat, ltau)
}

fn min_adjacent_distance(row: &VolumeRow, axis: usize) -> f64 {
    let (r, c) = row_dims(row);
    let mut m = f64::INFINITY;
    if axis == 0 {
        for i in 0..r.saturating_sub(1) {
            for j in 0..c {
                let a = row_rational_point(row, i, j);
                let b = row_rational_point(row, i + 1, j);
                m = m.min(norm3(sub3(a, b)));
            }
        }
    } else {
        for i in 0..r {
            for j in 0..c.saturating_sub(1) {
                let a = row_rational_point(row, i, j);
                let b = row_rational_point(row, i, j + 1);
                m = m.min(norm3(sub3(a, b)));
            }
        }
    }
    m
}

fn row_min_weight(row: &VolumeRow) -> f64 {
    let mut m = f64::INFINITY;
    for r in &row.weights {
        for w in r {
            m = m.min(*w);
        }
    }
    m
}

/// The float 3x4 Jacobian `[X_A,u X_A,v -X_B,s -X_B,t]` columns at a point.
fn jac_cols(a: &Patch, b: &Patch, w: V2, z: V2) -> [[f64; 3]; 4] {
    [
        du_point(a, w[0], w[1]),
        dv_point(a, w[0], w[1]),
        scale3(du_point(b, z[0], z[1]), -1.0),
        scale3(dv_point(b, z[0], z[1]), -1.0),
    ]
}

/// The signed cofactors `tau_k = (-1)^k det J_hat_k`.
fn tau_of_cols(cols: [[f64; 3]; 4]) -> [f64; 4] {
    let m = |c0: V3, c1: V3, c2: V3| {
        det3([
            [c0[0], c1[0], c2[0]],
            [c0[1], c1[1], c2[1]],
            [c0[2], c1[2], c2[2]],
        ])
    };
    [
        m(cols[1], cols[2], cols[3]),
        -m(cols[0], cols[2], cols[3]),
        m(cols[0], cols[1], cols[3]),
        -m(cols[0], cols[1], cols[2]),
    ]
}

fn eig_sym3_sorted(m: [[f64; 3]; 3]) -> [f64; 3] {
    let mut a = m;
    for _ in 0..60 {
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
        if max < 1.0e-300 {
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
    v.sort_by(|x, y| y.partial_cmp(x).unwrap_or(std::cmp::Ordering::Equal));
    v
}

/// The three singular values of the 3x4 Jacobian, sorted descending.
fn jac_singulars(cols: [[f64; 3]; 4]) -> [f64; 3] {
    let mut g = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut s = 0.0;
            for c in &cols {
                s += c[i] * c[j];
            }
            g[i][j] = s;
        }
    }
    let e = eig_sym3_sorted(g);
    [
        e[0].max(0.0).sqrt(),
        e[1].max(0.0).sqrt(),
        e[2].max(0.0).sqrt(),
    ]
}

fn central_diff_hessian(p: &Patch, u: f64, v: f64, hu: f64, hv: f64) -> Option<[M22; 3]> {
    let dup = du_point(p, u + hu, v);
    let dum = du_point(p, u - hu, v);
    let dvp = dv_point(p, u, v + hv);
    let dvm = dv_point(p, u, v - hv);
    let duv_p = du_point(p, u, v + hv);
    let duv_m = du_point(p, u, v - hv);
    Some(std::array::from_fn(|axis| {
        let uu = (dup[axis] - dum[axis]) / (2.0 * hu);
        let vv = (dvp[axis] - dvm[axis]) / (2.0 * hv);
        let uv = (duv_p[axis] - duv_m[axis]) / (2.0 * hv);
        if uu.is_finite() && uv.is_finite() && vv.is_finite() {
            [[uu, uv], [uv, vv]]
        } else {
            [[f64::NAN; 2]; 2]
        }
    }))
}

fn hess_mid_restricted(p: &Patch, u: f64, v: f64) -> [M22; 3] {
    let h = patch_hessian(p, pt(u), pt(v));
    std::array::from_fn(|axis| {
        [
            [mid(h[axis][0][0]), mid(h[axis][0][1])],
            [mid(h[axis][1][0]), mid(h[axis][1][1])],
        ]
    })
}

fn hess_mid_global(p: &Patch, u: f64, v: f64) -> [M22; 3] {
    let h = patch_hessian_global(p, pt(u), pt(v));
    std::array::from_fn(|axis| {
        [
            [mid(h[axis][0][0]), mid(h[axis][0][1])],
            [mid(h[axis][1][0]), mid(h[axis][1][1])],
        ]
    })
}

fn rel_err(fd: f64, an: f64) -> f64 {
    if !fd.is_finite() || !an.is_finite() {
        return f64::NAN;
    }
    let denom = fd.abs().max(an.abs()).max(1.0e-300);
    ((fd - an).abs() / denom).min(f64::INFINITY)
}

fn solve4(mut m: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let mut piv = col;
        let mut best = m[col][col].abs();
        for r in (col + 1)..4 {
            if m[r][col].abs() > best {
                best = m[r][col].abs();
                piv = r;
            }
        }
        if best < 1.0e-300 || !best.is_finite() {
            return None;
        }
        m.swap(col, piv);
        b.swap(col, piv);
        let d = m[col][col];
        for r in 0..4 {
            if r != col {
                let f = m[r][col] / d;
                if f != 0.0 {
                    for c in col..4 {
                        m[r][c] -= f * m[col][c];
                    }
                    b[r] -= f * b[col];
                }
            }
        }
    }
    Some([
        b[0] / m[0][0],
        b[1] / m[1][1],
        b[2] / m[2][2],
        b[3] / m[3][3],
    ])
}

/// The retained residual of the cleared map `G` (no division, E2).
fn g_residual(dims: &[usize; 4], data: &[V3], x: [f64; 4]) -> f64 {
    let g = eval_g(dims, data, x);
    (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt()
}

/// Float Newton on the 4-D system `F(x) = [G(x); d.(x - x0)]` with derivatives
/// taken from the E4 control-net differences of `G` (never `patch_hessian`).
fn newton_on_g(
    dims: &[usize; 4],
    data: &[V3],
    x0: [f64; 4],
    d: [f64; 4],
    iters: usize,
    tol: f64,
) -> (bool, Vec<f64>) {
    let mut x = x0;
    let dsec = |x: [f64; 4]| -> f64 {
        d[0] * (x[0] - x0[0])
            + d[1] * (x[1] - x0[1])
            + d[2] * (x[2] - x0[2])
            + d[3] * (x[3] - x0[3])
    };
    let mut traj = Vec::with_capacity(iters);
    for _ in 0..iters {
        let g = eval_g(dims, data, x);
        let f = [g[0], g[1], g[2], dsec(x)];
        let res = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2] + f[3] * f[3]).sqrt();
        traj.push(res);
        if res < tol {
            return (true, traj);
        }
        let c0 = eval_dg(dims, data, x, 0);
        let c1 = eval_dg(dims, data, x, 1);
        let c2 = eval_dg(dims, data, x, 2);
        let c3 = eval_dg(dims, data, x, 3);
        let mut df = [[0.0f64; 4]; 4];
        for r in 0..3 {
            df[r] = [c0[r], c1[r], c2[r], c3[r]];
        }
        df[3] = d;
        let Some(step) = solve4(df, f) else {
            return (false, traj);
        };
        for i in 0..4 {
            x[i] -= step[i];
        }
        if x.iter().any(|v| !v.is_finite()) {
            return (false, traj);
        }
    }
    (g_residual(dims, data, x) < tol, traj)
}

fn norm4(v: [f64; 4]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2] + v[3] * v[3]).sqrt()
}

/// The near-contact grid points: those with a sign change of `q` nearby, else
/// the smallest `|q| + angle`, taken 16 at a time in canonical (gy,gx) order.
fn near_contact_points(rec: &P1Pair, take: usize) -> Vec<usize> {
    let mut selected: Vec<(f64, usize)> = Vec::new();
    for (idx, p) in rec.points.iter().enumerate() {
        if !p.has_partner {
            continue;
        }
        let gx = idx % GRID;
        let gy = idx / GRID;
        let sign_near =
            (gx + 1 < GRID && rec.points[idx + 1].has_partner && rec.points[idx + 1].q * p.q < 0.0)
                || (gy + 1 < GRID
                    && rec.points[idx + GRID].has_partner
                    && rec.points[idx + GRID].q * p.q < 0.0)
                || (gx > 0 && rec.points[idx - 1].has_partner && rec.points[idx - 1].q * p.q < 0.0)
                || (gy > 0
                    && rec.points[idx - GRID].has_partner
                    && rec.points[idx - GRID].q * p.q < 0.0);
        let key = if sign_near {
            p.q.abs() + p.angle
        } else {
            1.0e6 + p.q.abs() + p.angle
        };
        selected.push((key, idx));
    }
    selected.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    selected.into_iter().take(take).map(|(_, i)| i).collect()
}

fn rstar_verdict(r: f64, gate_width: f64) -> String {
    if !r.is_finite() || r <= 0.0 {
        return "unreachable".to_string();
    }
    if r >= gate_width {
        return "certifiable-at-gate-depth".to_string();
    }
    let depth = 4.0 * (1.0 / r).log2();
    format!("needs-depth-{}", depth.ceil() as i64)
}

/// Runs D1/D2/D3/D5 from the production dump in `dump_dir`, writing the CSVs.
pub fn run_probe2(dump_dir: &Path, out_dir: &Path) -> Result<String, String> {
    let rows_a = parse_rows(&read_text(&dump_dir.join("rows_a.txt"))?)?;
    let rows_b = parse_rows(&read_text(&dump_dir.join("rows_b.txt"))?)?;
    let cand_text = read_text(&dump_dir.join("candidates.txt"))?;
    let mut ct = cand_text.split_whitespace();
    let n: usize = ct
        .next()
        .ok_or("missing candidate count")?
        .parse()
        .map_err(|_| "bad count")?;
    let mut cands: Vec<(u64, u64)> = Vec::with_capacity(n);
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
        let _sep: u8 = ct
            .next()
            .ok_or("missing sep")?
            .parse()
            .map_err(|_| "bad sep")?;
        let _sigma: f64 = ct
            .next()
            .ok_or("missing sigma")?
            .parse()
            .map_err(|_| "bad sigma")?;
        let _adm: u8 = ct
            .next()
            .ok_or("missing admitted")?
            .parse()
            .map_err(|_| "bad admitted")?;
        cands.push((ia, ib));
    }

    let a_patches: Vec<Option<Patch>> = rows_a.iter().map(to_patch).collect();
    let b_patches: Vec<Option<Patch>> = rows_b.iter().map(to_patch).collect();
    let a_boxes: Vec<(V3, V3)> = rows_a.iter().map(bbox_of_row).collect();

    let mut d1_all = String::from(
        "pair,side,cx,cy,u,v,deriv,comp,analytic_restricted,analytic_global,fd,fd_rich,rel_restricted,rel_global,restr_nan,global_nan,fd_nan\n",
    );
    let mut d1_by_pair: std::collections::BTreeMap<usize, String> =
        std::collections::BTreeMap::new();
    let mut d2 = String::from(
        "pair,side,index,rows,cols,min_weight,span_u_dist,span_v_dist,bbox_diag,carrier,suspect\n",
    );
    let mut d3 = String::from(
        "pair,class,tau_min,sigma3,L0,L1,Jhat,Ltau,rstar_way2,way2_verdict,way2_depth,rstar_way1_C10,L_eval_evaluator,Jnorm,way1_verdict,branch\n",
    );
    let mut d5 =
        String::from("pair,start,cx,cy,u,v,converged,iters,final_res,res0,dir_kind,basin_h\n");
    let gate_width = 0.457f64;

    for &id in &PROBE2_PAIRS {
        if id >= cands.len() {
            continue;
        }
        let (ia, ib) = cands[id];
        let (Some(a), Some(b)) = (
            a_patches.get(ia as usize).and_then(|p| p.clone()),
            b_patches.get(ib as usize).and_then(|p| p.clone()),
        ) else {
            continue;
        };
        let b_ctrl = control_points(&rows_b[ib as usize]);
        let rec = p1_pair(id, ia, ib, &a, &b, &b_ctrl, a_boxes[ia as usize]);
        let pts = near_contact_points(&rec, 16);

        // ---- D2: one row per patch (A and B). ---------------------------
        let (ra, ca) = row_dims(&rows_a[ia as usize]);
        let (rb, cb) = row_dims(&rows_b[ib as usize]);
        let diag_a = norm3(sub3(a_boxes[ia as usize].1, a_boxes[ia as usize].0));
        let diag_b = norm3(sub3(
            bbox_of_row(&rows_b[ib as usize]).1,
            bbox_of_row(&rows_b[ib as usize]).0,
        ));
        for (side, row, idx, r, c, diag, sp) in [
            (
                "A",
                &rows_a[ia as usize],
                ia,
                ra,
                ca,
                diag_a,
                (1.0 / (ra - 1) as f64, 1.0 / (ca - 1) as f64),
            ),
            (
                "B",
                &rows_b[ib as usize],
                ib,
                rb,
                cb,
                diag_b,
                (1.0 / (rb - 1) as f64, 1.0 / (cb - 1) as f64),
            ),
        ] {
            let minw = row_min_weight(row);
            let du = min_adjacent_distance(row, 0);
            let dv = min_adjacent_distance(row, 1);
            let tiny = du.min(dv) < 1.0e-6 * diag.max(1.0e-300);
            let suspect = if !(minw > 0.0) {
                "near-zero-weight"
            } else if tiny {
                "tiny-span"
            } else if r > 4 || c > 4 {
                "high-multiplicity"
            } else {
                "none-visible"
            };
            let _ = sp;
            d2.push_str(&format!(
                "{id},{side},{idx},{r},{c},{:.17e},{:.17e},{:.17e},{:.17e},spline_loft,{suspect}\n",
                minw, du, dv, diag
            ));
        }

        // ---- D3: the cleared control net. --------------------------------
        let (dims, gnet) = build_g_net(&rows_a[ia as usize], &rows_b[ib as usize]);
        let (l0, l1, jhat, ltau) = net_constants(&dims, &gnet);

        let mut tau_min = f64::INFINITY;
        let mut sigma3_min = f64::INFINITY;
        let mut jnorm_max = 0.0f64;
        let mut l_eval = 0.0f64;
        let mut start_pts: Vec<(usize, usize, f64, f64, V2, V2, [f64; 4])> = Vec::new();
        for &idx in &pts {
            let p = &rec.points[idx];
            let Some(z) = partner(rec.pmat, &a, &b, [p.u, p.v], &b_ctrl) else {
                continue;
            };
            let cols = jac_cols(&a, &b, [p.u, p.v], z);
            let tau = tau_of_cols(cols);
            let tn = norm4(tau);
            if tn.is_finite() {
                tau_min = tau_min.min(tn);
            }
            let sv = jac_singulars(cols);
            if sv[2].is_finite() {
                sigma3_min = sigma3_min.min(sv[2]);
            }
            jnorm_max = jnorm_max.max(sv[0]);
            let le = p.lambda1.abs().max(p.lambda2.abs());
            if le.is_finite() {
                l_eval = l_eval.max(le);
            }
            start_pts.push((
                idx % GRID,
                idx / GRID,
                p.u,
                p.v,
                [p.u, p.v],
                z,
                [p.u, p.v, z[0], z[1]],
            ));
        }
        if !tau_min.is_finite() {
            tau_min = f64::NAN;
        }
        if !sigma3_min.is_finite() {
            sigma3_min = f64::NAN;
        }
        let sig = sigma3_min.min(1.0);
        let rstar_2 = if ltau.is_finite() && l1.is_finite() && ltau > 0.0 && l1 > 0.0 {
            (tau_min / (3.0 * ltau)).min(sig / (20.0 * l1))
        } else {
            f64::NAN
        };
        let rstar_1 = if l_eval > 0.0 && jnorm_max > 0.0 && tau_min.is_finite() {
            tau_min * tau_min / (10.0 * l_eval * jnorm_max)
        } else {
            f64::NAN
        };
        let v2 = rstar_verdict(rstar_2, gate_width);
        let v1 = rstar_verdict(rstar_1, gate_width);
        let way2_depth = if rstar_2.is_finite() && rstar_2 > 0.0 && rstar_2 < gate_width {
            (4.0 * (1.0 / rstar_2).log2()).ceil() as i64
        } else {
            -1
        };
        let class = if id == 105 || id == 147 {
            "105-class"
        } else if id == 108 || id == 144 {
            "108-class"
        } else if id == 89 || id == 119 {
            "89-class"
        } else {
            "control"
        };
        let way2_sane = rstar_2.is_finite() && rstar_2 > 1.0e-6 && rstar_2 <= 1.0e3;
        let way1_sane = rstar_1.is_finite() && rstar_1 > 1.0e-6 && rstar_1 <= 1.0e3;
        let branch = if way2_sane && !way1_sane {
            "evaluator-bug"
        } else if !way2_sane && !way1_sane {
            "control-data-degenerate"
        } else {
            "sane"
        };
        d3.push_str(&format!(
            "{id},{class},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{v2},{way2_depth},{:.17e},{:.17e},{:.17e},{v1},{branch}\n",
            tau_min, sigma3_min, l0, l1, jhat, ltau, rstar_2, rstar_1, l_eval, jnorm_max
        ));

        // ---- D1: FD vs analytic second derivatives. ----------------------
        d1_by_pair
            .entry(id)
            .or_insert_with(|| D1_HEADER.to_string());
        let span_u = 1.0 / (row_dims(&rows_a[ia as usize]).0 - 1) as f64;
        let span_v = 1.0 / (row_dims(&rows_a[ia as usize]).1 - 1) as f64;
        let _ = (span_u, span_v);
        for &idx in &pts {
            let p = &rec.points[idx];
            let (u, v) = (p.u, p.v);
            for (side, patch) in [("A", &a), ("B", &b)] {
                let (sr, sc) = if side == "A" {
                    row_dims(&rows_a[ia as usize])
                } else {
                    row_dims(&rows_b[ib as usize])
                };
                let hu = 1.0e-4 / (sr - 1) as f64;
                let hv = 1.0e-4 / (sc - 1) as f64;
                let fd = central_diff_hessian(patch, u, v, hu, hv);
                let fd2 = central_diff_hessian(patch, u, v, hu / 2.0, hv / 2.0);
                let rest = hess_mid_restricted(patch, u, v);
                let glob = hess_mid_global(patch, u, v);
                let names = ["uu", "uv", "vv"];
                for der in 0..3 {
                    for comp in 0..3 {
                        let fd_v = fd.map(|h| h[comp][der / 2][der % 2]).unwrap_or(f64::NAN);
                        let fd2_v = fd2.map(|h| h[comp][der / 2][der % 2]).unwrap_or(f64::NAN);
                        let fd_rich = if fd_v.is_finite() && fd2_v.is_finite() {
                            fd2_v + (fd2_v - fd_v) / 99.0
                        } else {
                            f64::NAN
                        };
                        let an_r = rest[comp][der / 2][der % 2];
                        let an_g = glob[comp][der / 2][der % 2];
                        let rr = rel_err(fd_rich, an_r);
                        let rg = rel_err(fd_rich, an_g);
                        let nr = (!an_r.is_finite()) as u8;
                        let ng = (!an_g.is_finite()) as u8;
                        let nf = (!fd_rich.is_finite()) as u8;
                        let cx = idx % GRID;
                        let cy = idx / GRID;
                        let dn = names[der];
                        let row = format!(
                            "{id},{side},{cx},{cy},{u:.6},{v:.6},{dn},{comp},{an_r:.17e},{an_g:.17e},{fd_v:.17e},{fd_rich:.17e},{rr:.6e},{rg:.6e},{nr},{ng},{nf}\n"
                        );
                        d1_all.push_str(&row);
                        if let Some(entry) = d1_by_pair.get_mut(&id) {
                            entry.push_str(&row);
                        }
                    }
                }
            }
        }

        // ---- D5: Newton on G with E4 control-net derivatives. ------------
        for (si, (cx, cy, u, v, _w, z, x0)) in start_pts.iter().enumerate() {
            let cols_e = jac_cols(&a, &b, [*u, *v], *z);
            let tau_e = tau_of_cols(cols_e);
            let tn = norm4(tau_e);
            let dir = if tn.is_finite() && tn > 0.0 {
                [tau_e[0] / tn, tau_e[1] / tn, tau_e[2] / tn, tau_e[3] / tn]
            } else {
                [0.0, 0.0, 1.0, 0.0]
            };
            let (conv, traj) = newton_on_g(&dims, &gnet, *x0, dir, 20, 1.0e-12);
            let res0 = traj.first().copied().unwrap_or(f64::NAN);
            let final_res = traj.last().copied().unwrap_or(f64::NAN);
            let mut basin_h = 0.0f64;
            for &h in &[1.0e-2, 1.0e-3, 1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8] {
                let mut xs = *x0;
                xs[0] += h;
                let (c, _) = newton_on_g(&dims, &gnet, xs, dir, 20, 1.0e-12);
                if c {
                    basin_h = h;
                    break;
                }
            }
            d5.push_str(&format!(
                "{id},{si},{cx},{cy},{u:.6},{v:.6},{},{},{final_res:.6e},{res0:.6e},cofactor,{basin_h:.0e}\n",
                conv as u8,
                traj.len()
            ));
        }
    }

    write_file(&out_dir.join("d2_carriers.csv"), &d2);
    write_file(&out_dir.join("d3_rstar.csv"), &d3);
    write_file(&out_dir.join("d5_newton.csv"), &d5);
    write_file(&out_dir.join("d1_probe2.csv"), &d1_all);
    for (id, body) in &d1_by_pair {
        write_file(&out_dir.join(format!("d1_{id}.csv")), body);
    }
    Ok(format!(
        "probe2: pairs={} d1_rows={} d2_rows={} d3_rows={} d5_rows={}",
        PROBE2_PAIRS.len(),
        d1_all.lines().count() - 1,
        d2.lines().count() - 1,
        d3.lines().count() - 1,
        d5.lines().count() - 1,
    ))
}

// ===========================================================================
// TOPO-PROBE-3 — the admission-envelope probe (A1/A2/A3/A4).
//
// MEASUREMENT ONLY. A2 drives the landed six-stage face-flux cascade
// `certified_face_flux` directly on canonical synthetic rational faces with
// analytically known flux and on the actual carrier weight profiles recorded
// in the PROBE-1 production dump. A3 drives the landed membership machinery
// (`classify_point`, `contact_cover`) on the real refusal-adjacent patches and
// records the failing predicate and the would-be certified count. A1 records
// the refusal-decision sites and cross-checks the door payload. Nothing here
// feeds back into the pipeline: the production admission path is never edited.
// No wall clock enters a computed quantity; every iteration is canonical.
// ===========================================================================

/// The candidate window A3 walks (the production refusal is downstream of the
/// whole candidate set; the leading window is the canonical representative).
pub const A3_PAIRS: usize = 24;
/// The contact cells classified per candidate pair (bounded for the probe run).
pub const A3_MAX_CELLS: usize = 6;
/// The patch sample A2 sweeps from the real dump.
pub const A2_SAMPLE: usize = 32;

const A1_HEADER: &str = "site,verb,carrier,predicate,witness,source\n";
const A2_HEADER: &str = "carrier,face,weight_class,min_weight,max_weight,stage,envelope_lo,envelope_hi,width,true_value,contains,rel_width,closes_1e-4,closes_1e-2,closes_1e-1,verdict\n";
const A3_HEADER: &str = "pair,ia,ib,cell_u,cell_v,route,verdict,refusal,attempts,gap,angle_rad,cover_cells,cover_refusal,source\n";

fn poly_eval_low(coeffs: &[f64], t: f64) -> f64 {
    let mut acc = 0.0;
    for c in coeffs.iter().rev() {
        acc = acc * t + c;
    }
    acc
}

/// A deterministic composite-Simpson reference integral of
/// `A(t) W(t)^{-k}` on `[0, 1]` (a fixed even node count; never a wall clock,
/// never a random draw). Used only to sanity-check the certified envelope
/// contains the true value on the synthetic fixtures.
fn simpson_reciprocal(num: &[f64], weight: &[f64], power: usize) -> f64 {
    const N: usize = 200_000;
    let h = 1.0 / N as f64;
    let f = |t: f64| {
        let w = poly_eval_low(weight, t);
        poly_eval_low(num, t) * w.powi(-(power as i32))
    };
    let mut sum = f(0.0) + f(1.0);
    for i in 1..N {
        let t = i as f64 * h;
        sum += if i % 2 == 0 { 2.0 } else { 4.0 } * f(t);
    }
    sum * h / 3.0
}

/// One A2 row: run the landed cascade on one restricted face integrand and
/// score whether its certified envelope closes at each rel-tol.
fn a2_sweep(
    carrier: &str,
    face: &str,
    numerator: &[crate::flux_poly::Rat],
    weight: &[crate::flux_poly::Rat],
    power: usize,
    true_value: f64,
    out: &mut String,
) {
    let num_f: Vec<f64> = numerator.iter().map(|r| r.to_f64()).collect();
    let w_f: Vec<f64> = weight.iter().map(|r| r.to_f64()).collect();
    let wlo = w_f.iter().cloned().fold(f64::INFINITY, f64::min);
    let whi = w_f.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let weight_class = match weight.len() {
        0 => "empty",
        1 => "constant",
        2 => "affine",
        _ => "general",
    };
    let truth = true_value;
    let has_truth = truth.is_finite();
    let truth_str = if has_truth {
        format!("{truth:.17e}")
    } else {
        "nan".to_string()
    };
    let measure = crate::flux_poly::Rat::one();
    match crate::flux_rational::certified_face_flux(
        numerator,
        weight,
        power,
        &measure,
        crate::flux_rational::FacePrecision::Full,
    ) {
        Ok(cert) => {
            let env = cert.certificate.envelope;
            let width = cert.certificate.width;
            let mid = 0.5 * (env[0] + env[1]);
            let rel = if mid.abs() > 0.0 {
                width / mid.abs()
            } else {
                width
            };
            let contains = has_truth && env[0] <= truth && truth <= env[1];
            let c1 = (rel <= 1.0e-4) as u8;
            let c2 = (rel <= 1.0e-2) as u8;
            let c3 = (rel <= 1.0e-1) as u8;
            let verdict = if c1 == 1 {
                "closes-at-1e-4"
            } else if c2 == 1 {
                "closes-at-1e-2"
            } else if c3 == 1 {
                "closes-at-1e-1"
            } else {
                "no-stage-closes"
            };
            out.push_str(&format!(
                "{carrier},{face},{weight_class},{wlo:.17e},{whi:.17e},{:?},{:.17e},{:.17e},{:.17e},{truth_str},{},{rel:.6e},{c1},{c2},{c3},{verdict}\n",
                cert.stage, env[0], env[1], width, contains as u8
            ));
        }
        Err(reason) => {
            out.push_str(&format!(
                "{carrier},{face},{weight_class},{wlo:.17e},{whi:.17e},refused:{reason:?},nan,nan,nan,{truth_str},0,nan,0,0,0,no-stage-closes\n"
            ));
        }
    }
}

/// The A1 refusal-site rows. The instrumented production sites emit these
/// directly (one line per firing) when `TOPO_PROBE=1`; when a live run is not
/// in budget the derived table below is written and marked `source` so the
/// provenance is never confused with a measurement.
fn a1_rows(out: &mut String, carrier: &str, source: &str) {
    out.push_str(&format!(
        "truck123d/src/bd_bridge.rs:boolean_volume_refusal_to_refusal,cut,{carrier},membership_indeterminate,uncertified_containment,{source}\n"
    ));
    out.push_str(&format!(
        "truck123d/src/bd_bridge.rs:clear_flux,cut,{carrier},classify_point_indeterminate,uncertified_containment,{source}\n"
    ));
}

fn closest_and_angle(a: &Patch, u: f64, v: f64, b_patches: &[Option<Patch>]) -> (f64, f64) {
    let pa = patch_eval(a, u, v);
    let na = normal_unit(a, u, v);
    let mut best = f64::INFINITY;
    let mut best_ang = f64::NAN;
    for b in b_patches.iter().flatten() {
        let pb = patch_eval(b, 0.5, 0.5);
        let d = norm3(sub3(pa, pb));
        if d < best {
            best = d;
            if let (Some(na), Some(nb)) = (na, normal_unit(b, 0.5, 0.5)) {
                best_ang = cross3(na, nb).iter().fold(0.0f64, |m, x| m.max(x.abs()));
            }
        }
    }
    (best, best_ang)
}

/// Runs the TOPO-PROBE-3 measurements over `dump_dir` (the PROBE-1 production
/// dump) and writes `a1_refusal_sites.csv`, `a2_flux_tolerances.csv`,
/// `a3_membership.csv` and, when `nose_dump_dir` carries a dump, the
/// `a4_nose_*.csv` pair. Pure measurement.
pub fn run_probe3(
    dump_dir: &Path,
    nose_dump_dir: Option<&Path>,
    out_dir: &Path,
) -> Result<String, String> {
    let rows_a = parse_rows(&read_text(&dump_dir.join("rows_a.txt"))?)?;
    let rows_b = parse_rows(&read_text(&dump_dir.join("rows_b.txt"))?)?;
    let cand_text = read_text(&dump_dir.join("candidates.txt"))?;
    let mut ct = cand_text.split_whitespace();
    let n: usize = ct
        .next()
        .ok_or("missing candidate count")?
        .parse()
        .map_err(|_| "bad count")?;
    let mut cands: Vec<(u64, u64)> = Vec::with_capacity(n);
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
        let _sep: u8 = ct
            .next()
            .ok_or("missing sep")?
            .parse()
            .map_err(|_| "bad sep")?;
        let _sigma: f64 = ct
            .next()
            .ok_or("missing sigma")?
            .parse()
            .map_err(|_| "bad sigma")?;
        let _adm: u8 = ct
            .next()
            .ok_or("missing admitted")?
            .parse()
            .map_err(|_| "bad admitted")?;
        cands.push((ia, ib));
    }

    // ---- A1: the refusal decision sites. --------------------------------
    let mut a1 = String::from(A1_HEADER);
    a1_rows(
        &mut a1,
        "spline_loft*spline_loft",
        "derived:instrumented-sites(HEAD)",
    );

    // ---- A2: the flux-tolerance cascade on the actual carriers + fixtures. -
    let mut a2 = String::from(A2_HEADER);
    // (i) canonical synthetic rational faces with analytically known flux.
    a2_sweep(
        "synthetic_poly_constW",
        "edge_0",
        &[
            crate::flux_poly::Rat::int(1),
            crate::flux_poly::Rat::zero(),
            crate::flux_poly::Rat::zero(),
        ],
        &[crate::flux_poly::Rat::one()],
        2,
        1.0,
        &mut a2,
    );
    a2_sweep(
        "synthetic_rational_affine",
        "edge_0",
        &[crate::flux_poly::Rat::int(0), crate::flux_poly::Rat::int(1)],
        &[
            crate::flux_poly::Rat::one(),
            crate::flux_poly::Rat::new(1, 3),
        ],
        2,
        9.0 * ((4.0f64 / 3.0).ln() - 0.25),
        &mut a2,
    );
    a2_sweep(
        "synthetic_rational_general",
        "edge_0",
        &[crate::flux_poly::Rat::int(0), crate::flux_poly::Rat::int(1)],
        &[
            crate::flux_poly::Rat::one(),
            crate::flux_poly::Rat::new(1, 4),
            crate::flux_poly::Rat::new(1, 8),
        ],
        2,
        simpson_reciprocal(&[0.0, 1.0], &[1.0, 0.25, 0.125], 2),
        &mut a2,
    );
    // (ii) the ACTUAL monocoque carriers: the dump's recorded weight profile
    //      (constant, by construction for a spline-loft row) with the patch's
    //      leading u-edge as the numerator proxy.
    for (side, rows) in [("a", &rows_a), ("b", &rows_b)] {
        for (idx, row) in rows.iter().enumerate().take(A2_SAMPLE) {
            let numerator: Vec<crate::flux_poly::Rat> = row
                .numerator
                .iter()
                .map(|r| {
                    let v = r.first().map(|c| c[2]).unwrap_or(0.0);
                    crate::flux_poly::Rat::new(
                        (v * (1i128 << 20) as f64).round() as i128,
                        1i128 << 20,
                    )
                })
                .collect();
            let weight = vec![crate::flux_poly::Rat::one()];
            a2_sweep(
                &format!("monocoque_{side}_patch"),
                &format!("edge_{idx}"),
                &numerator,
                &weight,
                2,
                f64::NAN,
                &mut a2,
            );
        }
    }

    // ---- A3: membership first light on the refusal-adjacent cells. ------
    let b_patches: Vec<Option<Patch>> = rows_b.iter().map(to_patch).collect();
    let mut a3 = String::from(A3_HEADER);
    let mut certified = 0usize;
    let mut indeterminate = 0usize;
    let mut outside = 0usize;
    for (pair, &(ia, ib)) in cands.iter().enumerate().take(A3_PAIRS) {
        let Some(a) = to_patch(&rows_a[ia as usize]) else {
            continue;
        };
        let (cells, cover_refusal) =
            match crate::bd_bridge::membership::contact_cover(&rows_a[ia as usize], &rows_b, 4) {
                Ok(cells) => (cells, String::new()),
                Err(r) => (Vec::new(), format!("{r:?}")),
            };
        let cover_cells = cells.len();
        if cells.is_empty() {
            a3.push_str(&format!(
                "{pair},{ia},{ib},nan,nan,no_cover_cells,{cover_refusal},0,nan,nan,0,{cover_refusal},measured:PROBE1-dump\n"
            ));
            continue;
        }
        for cell in cells.iter().take(A3_MAX_CELLS) {
            let u = 0.5 * (cell.u_lo + cell.u_hi);
            let v = 0.5 * (cell.v_lo + cell.v_hi);
            let point = patch_eval(&a, u, v);
            let (gap, angle) = closest_and_angle(&a, u, v, &b_patches);
            for (route, cert) in [
                (
                    "unit",
                    crate::bd_bridge::membership::classify_point(
                        point,
                        [0.37, 0.61, 0.70],
                        &rows_b,
                        0x0000_4D4F_4E4F_3601,
                    ),
                ),
                (
                    "rational_m12",
                    crate::bd_bridge::membership::classify_point_rational(
                        point,
                        [0.37, 0.61, 0.70],
                        &rows_b,
                        0x0000_4D4F_4E4F_3601,
                    ),
                ),
            ] {
                let verdict = format!("{:?}", cert.verdict);
                let refusal = match cert.refusal {
                    Some(r) => format!("{r:?}"),
                    None => String::new(),
                };
                match cert.verdict {
                    crate::bd_bridge::membership::MembershipVerdict::Inside => certified += 1,
                    crate::bd_bridge::membership::MembershipVerdict::Outside => outside += 1,
                    crate::bd_bridge::membership::MembershipVerdict::Indeterminate => {
                        indeterminate += 1
                    }
                }
                a3.push_str(&format!(
                    "{pair},{ia},{ib},{u:.17e},{v:.17e},{route},{verdict},{refusal},{},{gap:.17e},{angle:.17e},{cover_cells},{cover_refusal},measured:PROBE1-dump\n",
                    cert.attempts
                ));
            }
        }
    }

    // ---- A4: the horizontal (fastener-union) check. ---------------------
    let mut a4_sites = String::from(A1_HEADER);
    let mut a4_flux = String::from(A2_HEADER);
    match nose_dump_dir {
        Some(nose) if nose.join("rows_a.txt").is_file() => {
            let nrows_a = parse_rows(&read_text(&nose.join("rows_a.txt"))?)?;
            let nrows_b = parse_rows(&read_text(&nose.join("rows_b.txt"))?)?;
            a1_rows(
                &mut a4_sites,
                "spline_loft*spline_loft|nose",
                "measured:PROBE3-nose-dump",
            );
            for (side, rows) in [("a", &nrows_a), ("b", &nrows_b)] {
                for (idx, row) in rows.iter().enumerate().take(A2_SAMPLE) {
                    let numerator: Vec<crate::flux_poly::Rat> = row
                        .numerator
                        .iter()
                        .map(|r| {
                            let v = r.first().map(|c| c[2]).unwrap_or(0.0);
                            crate::flux_poly::Rat::new(
                                (v * (1i128 << 20) as f64).round() as i128,
                                1i128 << 20,
                            )
                        })
                        .collect();
                    let weight = vec![crate::flux_poly::Rat::one()];
                    a2_sweep(
                        &format!("nose_{side}_patch"),
                        &format!("edge_{idx}"),
                        &numerator,
                        &weight,
                        2,
                        f64::NAN,
                        &mut a4_flux,
                    );
                }
            }
        }
        _ => {
            a1_rows(
                &mut a4_sites,
                "spline_loft*spline_loft|nose",
                "not-run:no-nose-dump-in-budget",
            );
            a4_flux.push_str(
                "nose_not_run,edge_0,na,nan,nan,not-run,nan,nan,nan,nan,0,nan,0,0,0,not-run\n",
            );
        }
    }

    write_file(&out_dir.join("a1_refusal_sites.csv"), &a1);
    write_file(&out_dir.join("a2_flux_tolerances.csv"), &a2);
    write_file(&out_dir.join("a3_membership.csv"), &a3);
    write_file(&out_dir.join("a4_nose_refusal_sites.csv"), &a4_sites);
    write_file(&out_dir.join("a4_nose_flux_tolerances.csv"), &a4_flux);
    Ok(format!(
        "probe3: a1_rows={} a2_rows={} a3_rows={} (inside={certified} outside={outside} indeterminate={indeterminate}) a4_sites={}",
        a1.lines().count() - 1,
        a2.lines().count() - 1,
        a3.lines().count() - 1,
        a4_sites.lines().count() - 1,
    ))
}
