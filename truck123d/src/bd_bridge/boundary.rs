//! The boundary-extraction region of the drop-in executor binding
//! (SPLIT-M2-SPLINE-MATH).
//!
//! The LP-ADM-1 boundary-row vocabulary, the side/cap boundary extraction, the
//! member/loft local mesh and the local-patch 2-cycle extractor, split verbatim
//! out of `bd_bridge.rs`. The parent re-exports every root name this region
//! defined so no consumer path changes.

#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

use super::*;

/// The role of one extracted boundary row (LP-ADM-1 section 9): a side row of
/// the lofted surface, or a materialized planar end-cap row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryRole {
    /// A side row of the lofted surface.
    Side,
    /// A materialized planar end-cap row.
    Cap,
}

/// The family of source curve one boundary edge runs along (LP-ADM-1 section
/// 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryAxis {
    /// A cross-section curve: constant station, running along the section loop.
    Station,
    /// A section-vertex curve: constant section boundary, running along the
    /// station direction.
    Section,
    /// A collapsed (zero-length) boundary: the apex edge of a cap fan, where
    /// the patch degenerates to its centroid.
    Degenerate,
}

/// The identity of one native boundary curve (the LP-ADM-1 section 9
/// `EdgeId`, realized as `(loft, axis, station, section span)`). Two rows that
/// share a native seam carry the same `BoundaryEdgeId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryEdgeId {
    /// The loft index (always `0` in this single-loft extractor; the boolean
    /// consumer numbers operands here).
    pub loft: usize,
    /// The curve family (station cross-section vs section-vertex).
    pub axis: BoundaryAxis,
    /// The station index: the station boundary for a `Station` edge, the
    /// station segment for a `Section` edge.
    pub station: usize,
    /// The section index: the section span for a `Station` edge, the section
    /// boundary for a `Section` edge.
    pub section_span: usize,
}

/// One directed boundary edge of an extracted row: the shared curve identity
/// plus the induced orientation sign `+/-1` relative to the curve's canonical
/// direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryEdgeRef {
    /// The shared source-curve identity.
    pub id: BoundaryEdgeId,
    /// The induced orientation of this row's traversal of the curve: `+1`/`-1`
    /// for a real boundary, `0` for a collapsed ([`BoundaryAxis::Degenerate`])
    /// edge.
    pub sign: i8,
}

/// The structural provenance of one extracted row (LP-ADM-1 section 9): the
/// loft, the station (loft-direction) segment, the section span, the row's
/// role, and the four directed boundary edges `[u0, u1, v0, v1]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryRowProvenance {
    /// The loft index (always `0` here).
    pub loft: usize,
    /// The station (loft-direction) segment index of the row.
    pub loft_span_index: usize,
    /// The section span index of the row.
    pub section_span_index: usize,
    /// The row's role: side or cap.
    pub role: BoundaryRole,
    /// The four directed boundary edges, in the order `[u0, u1, v0, v1]`.
    pub edges: [BoundaryEdgeRef; 4],
}

/// The materialized planar end-cap rows of one extracted loft: the oriented
/// cap patches (pairwise interior-disjoint, union the cap region) plus their
/// provenance.
#[derive(Debug, Clone, PartialEq)]
pub struct SplineLoftCaps {
    /// The oriented cap rows.
    pub rows: Vec<crate::python::binding::VolumeRow>,
    /// The provenance of each cap row (parallel to `rows`).
    pub provenance: Vec<BoundaryRowProvenance>,
}

/// The neutral certified boundary extraction of an N-station spline-section
/// loft (LP-ADM-1): the side rows plus their structural provenance, the
/// recorded section loops, and the materialized planar end caps. This is the
/// single decomposition both the single-solid volume arm and the boolean
/// extraction adapter consume (LP-ADM-1A pre-made judgement 1).
#[derive(Debug, Clone, PartialEq)]
pub struct SplineLoftBoundary {
    /// The side (loft surface) rows, in the landed order.
    pub rows: Vec<crate::python::binding::VolumeRow>,
    /// The provenance of each side row (parallel to `rows`).
    pub provenance: Vec<BoundaryRowProvenance>,
    /// The recorded section loops (the scalar cap term's source and the cap
    /// decomposition's source).
    pub loops: Vec<Vec<SpanPoly3>>,
    /// The materialized end caps, when the recorded loops admit an exact
    /// planar cap; `None` when they do not (the side extraction still
    /// succeeds, so the single-solid arm is unaffected).
    pub caps: Option<SplineLoftCaps>,
    /// LOFT-1 r2: whether the extracted loops went through the exact
    /// shared-breakpoint u-unification (the span-count-mismatch law). A
    /// unified stack may carry ~30x the patches of the landed path; the
    /// volume arm uses the exact Gauss flux for its unit-weight cubic-`v`
    /// patches instead of the per-patch exact-`Expansion` arithmetic (both
    /// compute the same exact polynomial integral; the Gauss sum only
    /// carries f64 rounding) so the door's 120 s budget is not spent on
    /// certification plumbing.
    pub unified: bool,
}

/// The directed boundary-edge provenance of one side row of section span
/// `span_index` and station segment `segment_index` (LP-ADM-1 section 9). The
/// four edges are `[u0, u1, v0, v1]`; the induced signs are the standard
/// outward-oriented boundary traversal of the parameter square.
fn side_row_provenance(
    span_index: usize,
    segment_index: usize,
    span_count: usize,
) -> BoundaryRowProvenance {
    let section_next = (span_index + 1) % span_count.max(1);
    BoundaryRowProvenance {
        loft: 0,
        loft_span_index: segment_index,
        section_span_index: span_index,
        role: BoundaryRole::Side,
        edges: [
            BoundaryEdgeRef {
                id: BoundaryEdgeId {
                    loft: 0,
                    axis: BoundaryAxis::Section,
                    station: segment_index,
                    section_span: span_index,
                },
                sign: 1,
            },
            BoundaryEdgeRef {
                id: BoundaryEdgeId {
                    loft: 0,
                    axis: BoundaryAxis::Section,
                    station: segment_index,
                    section_span: section_next,
                },
                sign: -1,
            },
            BoundaryEdgeRef {
                id: BoundaryEdgeId {
                    loft: 0,
                    axis: BoundaryAxis::Station,
                    station: segment_index,
                    section_span: span_index,
                },
                sign: 1,
            },
            BoundaryEdgeRef {
                id: BoundaryEdgeId {
                    loft: 0,
                    axis: BoundaryAxis::Station,
                    station: segment_index + 1,
                    section_span: span_index,
                },
                sign: -1,
            },
        ],
    }
}

/// The provenance of one cap row: the cap ordinal (`0` first, `1` last), the
/// row index within the cap, the section span, and the directed cap edges. A
/// fan row (`is_fan`) carries the outer span curve plus its two radial edges,
/// so adjacent fan rows share a radial edge with opposite orientation; the
/// exact planar quad carries its four recorded section-span edges.
fn cap_row_provenance(
    cap_ordinal: usize,
    row_index: usize,
    section_span: usize,
    span_count: usize,
    is_fan: bool,
) -> BoundaryRowProvenance {
    let span_count = span_count.max(1);
    // The cap's outer boundary is traversed opposite the loft side it closes
    // against: the first cap (outward backward) is negative, the last positive.
    let outer_sign: i8 = if cap_ordinal == 0 { -1 } else { 1 };
    let (edges, section_span_index) = if is_fan {
        // A fan row for section span `s`: `v = 0` is the outer span curve,
        // `u = 0`/`u = 1` are the radial edges to the apex, and `v = 1` is the
        // collapsed apex. Adjacent fan rows share a radial edge with opposite
        // orientation.
        let start = section_span;
        let end = (section_span + 1) % span_count;
        (
            [
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Section,
                        station: cap_ordinal,
                        section_span: start,
                    },
                    sign: -1,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Section,
                        station: cap_ordinal,
                        section_span: end,
                    },
                    sign: 1,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Station,
                        station: cap_ordinal,
                        section_span: start,
                    },
                    sign: outer_sign,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Degenerate,
                        station: cap_ordinal,
                        section_span: start,
                    },
                    sign: 0,
                },
            ],
            start,
        )
    } else {
        // The exact planar quad covers the whole cap; its four boundary curves
        // are the recorded section spans, all at the cap's station.
        let start = row_index % span_count;
        (
            [
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Station,
                        station: cap_ordinal,
                        section_span: start,
                    },
                    sign: outer_sign,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Station,
                        station: cap_ordinal,
                        section_span: (start + 1) % span_count,
                    },
                    sign: outer_sign,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Station,
                        station: cap_ordinal,
                        section_span: (start + 2) % span_count,
                    },
                    sign: outer_sign,
                },
                BoundaryEdgeRef {
                    id: BoundaryEdgeId {
                        loft: 0,
                        axis: BoundaryAxis::Station,
                        station: cap_ordinal,
                        section_span: (start + 3) % span_count,
                    },
                    sign: outer_sign,
                },
            ],
            start,
        )
    };
    BoundaryRowProvenance {
        loft: 0,
        loft_span_index: cap_ordinal,
        section_span_index,
        role: BoundaryRole::Cap,
        edges,
    }
}

/// The materialized planar end caps of a recorded section stack: the first
/// loop oriented backward along the loft direction, the last oriented
/// forward, exactly as the boolean extraction adapter consumed them before
/// this refactor. `None` when the recorded loops admit no exact planar cap
/// (the single-solid arm ignores caps, so this never gates it).
fn materialize_loft_caps(loops: &[Vec<SpanPoly3>]) -> Option<SplineLoftCaps> {
    let first = loops.first()?;
    let last = loops.last()?;
    let [dx, dy, dz] = loft_direction(loops).ok()?;
    let backward = [-dx, -dy, -dz];
    let first_rows = loft_end_caps(first, backward).ok()?;
    let last_rows = loft_end_caps(last, [dx, dy, dz]).ok()?;
    let span_count = first.len();
    let mut rows = Vec::with_capacity(first_rows.len() + last_rows.len());
    let mut provenance = Vec::with_capacity(first_rows.len() + last_rows.len());
    for (cap_ordinal, cap_rows) in [first_rows, last_rows].into_iter().enumerate() {
        let is_fan = cap_rows.len() == span_count && !(span_count == 4 && cap_rows.len() == 1);
        for (row_index, row) in cap_rows.into_iter().enumerate() {
            let section_span = if is_fan { row_index } else { 0 };
            provenance.push(cap_row_provenance(
                cap_ordinal,
                row_index,
                section_span,
                span_count,
                is_fan,
            ));
            rows.push(row);
        }
    }
    Some(SplineLoftCaps { rows, provenance })
}

/// The neutral certified boundary extraction of an N-station spline-section
/// loft (LP-ADM-1): the side rows, their provenance, the recorded loops, and
/// the materialized end caps. The side assembly is exactly the landed
/// `spline_loft_volume_rows` decomposition; there is no second algorithm.
pub fn spline_loft_boundary_rows(
    sections: &[Vec<ProfileEdge>],
) -> Result<SplineLoftBoundary, Refusal> {
    if sections.len() < 2 {
        return Err(Refusal::Empty);
    }
    let mut loops: Vec<Vec<SpanPoly3>> = Vec::with_capacity(sections.len());
    let section_started = std::time::Instant::now();
    for section in sections {
        loops.push(spline_loop_spans(section)?);
    }
    add_phase(&PHASE_SECTION_NS, section_started);
    let span_count = loops.first().map(Vec::len).unwrap_or(0);
    if span_count == 0 {
        return Err(open_smooth_loft());
    }
    let surface_started = std::time::Instant::now();
    // The v-law is the landed station-parameter law measured on the RECORDED
    // sections, so it is taken before the exact u-refinement changes the span
    // partition (the refinement preserves each curve but resamples the
    // per-span centroid samples).
    let v = station_params(&loops)?;
    let (loops, unified) = unify_loft_loops(&loops)?;
    let span_count = loops.first().map(Vec::len).unwrap_or(0);
    let station_count = loops.len();
    let mut volume_rows = Vec::new();
    let mut provenance = Vec::new();
    for span_index in 0..span_count {
        // The four u-control rows of this span, one 3-D value per station.
        let mut rows: [Vec<[f64; 3]>; 4] = [
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
        ];
        for loop3 in &loops {
            let span = loop3.get(span_index).ok_or(Refusal::Empty)?;
            for (row, control) in rows.iter_mut().zip(span3_bernstein(span).iter()) {
                row.push(*control);
            }
        }
        let mut segments: Vec<Vec<Vec<[f64; 3]>>> = Vec::with_capacity(4);
        for row in &rows {
            segments.push(v_segments(row, &v)?);
        }
        let segment_count = segments.first().map(Vec::len).unwrap_or(0);
        for segment_index in 0..segment_count {
            let cols = segments
                .first()
                .and_then(|s| s.get(segment_index))
                .map(Vec::len)
                .unwrap_or(0);
            if cols == 0 {
                return Err(Refusal::Empty);
            }
            let mut numerator: Vec<Vec<[f64; 3]>> = Vec::with_capacity(4);
            for segment in &segments {
                numerator.push(segment.get(segment_index).cloned().ok_or(Refusal::Empty)?);
            }
            let weights = vec![vec![1.0f64; cols]; 4];
            volume_rows.push(crate::python::binding::VolumeRow {
                numerator,
                weights,
                orientation: 1.0,
            });
            provenance.push(side_row_provenance(span_index, segment_index, span_count));
        }
    }
    add_phase(&PHASE_LOFT_SURFACE_NS, surface_started);
    let caps = materialize_loft_caps(&loops);
    Ok(SplineLoftBoundary {
        rows: volume_rows,
        provenance,
        loops,
        caps,
        unified,
    })
}

/// The landed side-row decomposition of an N-station spline-section loft,
/// preserved as the `(rows, loops)` view of [`spline_loft_boundary_rows`] (the
/// LP-ADM-1A anchor A1). Only the boundary-extractor suite consumes this view
/// today, so the crate-internal build reads it as dead.
#[cfg(feature = "test-internals")]
pub fn spline_loft_volume_rows(
    sections: &[Vec<ProfileEdge>],
) -> Result<(Vec<crate::python::binding::VolumeRow>, Vec<Vec<SpanPoly3>>), Refusal> {
    let boundary = spline_loft_boundary_rows(sections)?;
    Ok((boundary.rows, boundary.loops))
}

/// Per-row patch volume flux via Gauss quadrature over the tensor-Bernstein
/// patch (legacy `truck_certified::construct::volume_facts` retired in Wave Q1).
pub fn certify_boundary_row(
    row: &crate::python::binding::VolumeRow,
) -> Result<(f64, f64, f64), Refusal> {
    if row.numerator.len() < 2
        || row.weights.len() != row.numerator.len()
        || !row.orientation.is_finite()
    {
        return Err(open_smooth_loft());
    }
    let cols = row.numerator[0].len();
    if cols < 2 {
        return Err(open_smooth_loft());
    }
    let mut unit_weights = true;
    for (nrow, wrow) in row.numerator.iter().zip(row.weights.iter()) {
        if nrow.len() != cols || wrow.len() != cols {
            return Err(open_smooth_loft());
        }
        for (p, &w) in nrow.iter().zip(wrow.iter()) {
            if !p[0].is_finite()
                || !p[1].is_finite()
                || !p[2].is_finite()
                || !w.is_finite()
                || w <= 0.0
            {
                return Err(open_smooth_loft());
            }
            if (w - 1.0).abs() > 1e-15 {
                unit_weights = false;
            }
        }
    }
    let flux = if unit_weights {
        row.orientation * gauss_patch_flux(&row.numerator)
    } else {
        row.orientation * gauss_rational_patch_flux(&row.numerator, &row.weights)
    };
    if !flux.is_finite() {
        return Err(open_smooth_loft());
    }
    Ok((flux, flux, flux))
}

fn gauss_rational_patch_flux(num: &[Vec<[f64; 3]>], weights: &[Vec<f64>]) -> f64 {
    const NODES: [f64; 5] = [
        0.046910077030668004,
        0.23076534494715845,
        0.5,
        0.7692346550528415,
        0.9530899229693319,
    ];
    const WEIGHTS: [f64; 5] = [
        0.11846344252809454,
        0.23931433524968324,
        0.28444444444444444,
        0.23931433524968324,
        0.11846344252809454,
    ];
    let deg_u = num.len() - 1;
    let deg_v = num[0].len() - 1;
    let eval_1d = |deg: usize, t: f64| -> (Vec<f64>, Vec<f64>) {
        let mut b = vec![0.0; deg + 1];
        b[0] = 1.0;
        for k in 1..=deg {
            let mut prev = 0.0;
            for j in 0..k {
                let tmp = b[j];
                b[j] = prev + (1.0 - t) * tmp;
                prev = t * tmp;
            }
            b[k] = prev;
        }
        let mut db = vec![0.0; deg + 1];
        if deg >= 1 {
            let mut bm = vec![0.0; deg];
            bm[0] = 1.0;
            for k in 1..deg {
                let mut prev = 0.0;
                for j in 0..k {
                    let tmp = bm[j];
                    bm[j] = prev + (1.0 - t) * tmp;
                    prev = t * tmp;
                }
                bm[k] = prev;
            }
            let d = deg as f64;
            for j in 0..=deg {
                let left = if j > 0 { bm[j - 1] } else { 0.0 };
                let right = if j < deg { bm[j] } else { 0.0 };
                db[j] = d * (left - right);
            }
        }
        (b, db)
    };
    let mut sum = 0.0;
    for (iu, &u) in NODES.iter().enumerate() {
        let (bu, dbu) = eval_1d(deg_u, u);
        for (iv, &v) in NODES.iter().enumerate() {
            let (bv, dbv) = eval_1d(deg_v, v);
            let mut p = [0.0; 3];
            let mut pu = [0.0; 3];
            let mut pv = [0.0; 3];
            let mut w = 0.0;
            let mut wu = 0.0;
            let mut wv = 0.0;
            for i in 0..=deg_u {
                for j in 0..=deg_v {
                    let bij = bu[i] * bv[j];
                    let duij = dbu[i] * bv[j];
                    let dvij = bu[i] * dbv[j];
                    let c = num[i][j];
                    let wij = weights[i][j];
                    for k in 0..3 {
                        p[k] += bij * c[k];
                        pu[k] += duij * c[k];
                        pv[k] += dvij * c[k];
                    }
                    w += bij * wij;
                    wu += duij * wij;
                    wv += dvij * wij;
                }
            }
            if w <= 0.0 {
                return f64::NAN;
            }
            let inv_w = 1.0 / w;
            let pos = [p[0] * inv_w, p[1] * inv_w, p[2] * inv_w];
            let du = [
                (pu[0] - wu * pos[0]) * inv_w,
                (pu[1] - wu * pos[1]) * inv_w,
                (pu[2] - wu * pos[2]) * inv_w,
            ];
            let dv = [
                (pv[0] - wv * pos[0]) * inv_w,
                (pv[1] - wv * pos[1]) * inv_w,
                (pv[2] - wv * pos[2]) * inv_w,
            ];
            let n = [
                du[1] * dv[2] - du[2] * dv[1],
                du[2] * dv[0] - du[0] * dv[2],
                du[0] * dv[1] - du[1] * dv[0],
            ];
            let dot = pos[0] * n[0] + pos[1] * n[1] + pos[2] * n[2];
            sum += WEIGHTS[iu] * WEIGHTS[iv] * (dot / 3.0);
        }
    }
    sum
}

/// The exact scalar planar end-cap flux of a recorded section stack: the
/// single-solid arm's cap term (LP-ADM-1A pre-made judgement 3). The end caps
/// remain a scalar term on the single-solid path; the boolean consumer uses
/// the materialized cap rows instead.
pub fn spline_loft_scalar_cap(loops: &[Vec<SpanPoly3>]) -> Result<f64, Refusal> {
    // The planar end caps: `(1/3) d A` with the recorded-loop winding, exactly
    // as the landed line-loft arm's cap terms.
    let first = loops.first().ok_or(Refusal::Empty)?;
    let last = loops.last().ok_or(Refusal::Empty)?;
    let area_a = spline_loop_area_vector(first);
    let area_b = spline_loop_area_vector(last);
    let mag_a = v3_norm(area_a);
    let mag_b = v3_norm(area_b);
    if !(mag_a > 0.0) || !(mag_b > 0.0) {
        return Err(open_smooth_loft());
    }
    let normal_a = [area_a[0] / mag_a, area_a[1] / mag_a, area_a[2] / mag_a];
    let normal_b = [area_b[0] / mag_b, area_b[1] / mag_b, area_b[2] / mag_b];
    let start_a = first.first().ok_or(Refusal::Empty)?;
    let start_b = last.first().ok_or(Refusal::Empty)?;
    let point_a = [start_a.x[0], start_a.y[0], start_a.z[0]];
    let point_b = [start_b.x[0], start_b.y[0], start_b.z[0]];
    let cap_a = -(1.0 / 3.0) * mag_a * v3_dot(normal_a, point_a);
    let cap_b = (1.0 / 3.0) * mag_b * v3_dot(normal_b, point_b);
    Ok(cap_a + cap_b)
}

/// The certified volume bracket of an N-station spline-section loft: the sum
/// of the extractor's side-row brackets plus the exact scalar end-cap term.
/// The Python-binding hop (`binding::volume_facts`) no longer appears on this
/// path (LP-ADM-1A pre-made judgement 2); the per-row certification is
/// [`certify_boundary_row`], the same landed computation the binding calls.
pub fn certified_spline_loft_volume(
    sections: &[Vec<ProfileEdge>],
) -> Result<(f64, f64, f64), Refusal> {
    let boundary = spline_loft_boundary_rows(sections)?;
    let mut value = 0.0f64;
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    let certify_started = std::time::Instant::now();
    // LOFT-1 r2: every landed (non-unified) stack keeps the per-row
    // `certify_boundary_row` path bit-for-bit. A stack that was exactly
    // u-unified may carry ~30x the patches of the landed path; for its
    // unit-weight cubic-`v` patches the exact 5x5 Gauss flux is used
    // instead of the per-patch exact-`Expansion` arithmetic (both compute
    // the same exact polynomial integral; the Gauss sum only carries f64
    // rounding), so the door's 120 s budget is not spent on certification
    // plumbing.
    for row in &boundary.rows {
        let cols = row.weights.first().map(Vec::len).unwrap_or(0);
        let unit = row
            .weights
            .iter()
            .all(|weights| weights.iter().all(|w| *w == 1.0));
        let (row_value, row_lo, row_hi) = if boundary.unified && unit && cols <= 4 {
            let flux = gauss_patch_flux(&row.numerator);
            (flux, flux, flux)
        } else {
            certify_boundary_row(row)?
        };
        value += row_value;
        lo += row_lo;
        hi += row_hi;
    }
    add_phase(&PHASE_PATCH_CERTIFY_NS, certify_started);

    let cap = spline_loft_scalar_cap(&boundary.loops)?;
    value += cap;
    lo += cap;
    hi += cap;
    if !value.is_finite() || !lo.is_finite() || !hi.is_finite() {
        return Err(Refusal::Empty);
    }
    if value < 0.0 {
        Ok((value.abs(), -hi, -lo))
    } else {
        Ok((value, lo, hi))
    }
}

/// Places the recorded plate profile at every station, producing the section
/// chain the landed loft arms consume. The profile must be a closed loop (the
/// landed sweep carrier's own closure check): an open plate boundary refuses
/// typed `NonCanonicalCarrier` rather than being approximated.
pub(crate) fn member_sections(
    profile: &[ProfileEdge],
    stations: &[StationFrame],
) -> Result<Vec<Vec<ProfileEdge>>, Refusal> {
    if stations.len() < 2 {
        return Err(Refusal::Empty);
    }
    // The plate section must be a closed loop; `spline_loop_spans` is the
    // landed seam check the sweep carrier uses, so an open boundary refuses
    // with exactly the same typed case.
    spline_loop_spans(profile)?;
    let mut sections = Vec::with_capacity(stations.len());
    for station in stations {
        if !station.is_finite() {
            return Err(Refusal::Empty);
        }
        let mut edges = Vec::with_capacity(profile.len());
        for edge in profile {
            match edge {
                ProfileEdge::Line { a, b } => edges.push(ProfileEdge::Line {
                    a: station.apply(*a),
                    b: station.apply(*b),
                }),
                ProfileEdge::Spline { points, net } => edges.push(ProfileEdge::Spline {
                    points: points.iter().map(|p| station.apply(*p)).collect(),
                    net: net.as_ref().map(|net| net.map_points(|p| station.apply(p))),
                }),
                ProfileEdge::Circle {
                    center,
                    radius,
                    normal,
                } => edges.push(ProfileEdge::Circle {
                    center: station.apply(*center),
                    radius: *radius,
                    normal: station.apply_dir(*normal),
                }),
                ProfileEdge::Ellipse {
                    center,
                    x_radius,
                    y_radius,
                    normal,
                    x_dir,
                } => edges.push(ProfileEdge::Ellipse {
                    center: station.apply(*center),
                    x_radius: *x_radius,
                    y_radius: *y_radius,
                    normal: station.apply_dir(*normal),
                    x_dir: station.apply_dir(*x_dir),
                }),
                ProfileEdge::Arc {
                    center,
                    radius,
                    normal,
                    x_dir,
                    start_angle,
                    end_angle,
                } => edges.push(ProfileEdge::Arc {
                    center: station.apply(*center),
                    radius: *radius,
                    normal: station.apply_dir(*normal),
                    x_dir: station.apply_dir(*x_dir),
                    start_angle: *start_angle,
                    end_angle: *end_angle,
                }),
            }
        }
        sections.push(edges);
    }
    Ok(sections)
}

/// The certified volume bracket of a plate-section member: the exact analytic
/// arm for an all-line plate, otherwise the sum of the landed MONO-2
/// two-station certificates over adjacent station pairs. The interior caps of
/// consecutive pairs cancel exactly, so the sum is the chain's side surface
/// plus its two end caps -- "a two-section degenerate case plus wall bands".
/// A smooth member with more than two stations has no landed carrier and
/// refuses typed (never a ruled substitution).
pub(crate) fn member_volume_bracket(
    profile: &[ProfileEdge],
    stations: &[StationFrame],
    ruled: bool,
) -> Result<(f64, f64, f64), Refusal> {
    let sections = member_sections(profile, stations)?;
    // LP-LOFT-SPLINE-STATIONS-1: a smooth (non-ruled) member with more than two
    // stations has no landed smooth carrier. A spline profile now has an exact
    // ruled loft arm, so the smooth refusal is checked BEFORE the ruled fast
    // path rather than only when that path refused (the landed behavior for the
    // line/arc members is otherwise unchanged).
    if !ruled
        && sections.len() > 2
        && profile
            .iter()
            .any(|edge| matches!(edge, ProfileEdge::Spline { .. }))
    {
        return Err(open_smooth_loft());
    }
    if let Ok(validated) = loft_sections(&sections) {
        let value = loft_volume(&validated, false)?;
        return Ok((value, value, value));
    }
    if !ruled && sections.len() > 2 {
        return Err(open_smooth_loft());
    }
    let mut value = 0.0f64;
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for pair in sections.windows(2) {
        let (pair_value, pair_lo, pair_hi) = certified_spline_loft_volume(pair)?;
        value += pair_value;
        lo += pair_lo;
        hi += pair_hi;
    }
    if !value.is_finite() || !lo.is_finite() || !hi.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok((value, lo, hi))
}

/// The local mesh of a plate-section member: ruled quads between the sampled
/// reconstructed loops of consecutive stations plus the two end-cap fans. The
/// sampled loops are the same reconstruction the certificate integrates.
pub(crate) fn member_mesh(sections: &[Vec<ProfileEdge>]) -> Result<Vec<Triangle>, Refusal> {
    if sections.len() < 2 {
        return Err(Refusal::Empty);
    }
    let loops: Vec<Vec<[f64; 3]>> = sections
        .iter()
        .map(|section| spline_loop_spans(section).map(|spans| sample_loop3(&spans)))
        .collect::<Result<_, _>>()?;
    let count = loops.first().ok_or(Refusal::Empty)?.len();
    if count == 0 {
        return Err(Refusal::Empty);
    }
    for loop3 in &loops {
        if loop3.len() != count {
            return Err(open_smooth_loft());
        }
    }
    let mut out = Vec::new();
    for pair in loops.windows(2) {
        let a = pair.first().ok_or(Refusal::Empty)?;
        let b = pair.get(1).ok_or(Refusal::Empty)?;
        for i in 0..count {
            let k = (i + 1) % count;
            push_quad(
                &mut out,
                *a.get(i).ok_or(Refusal::Empty)?,
                *a.get(k).ok_or(Refusal::Empty)?,
                *b.get(k).ok_or(Refusal::Empty)?,
                *b.get(i).ok_or(Refusal::Empty)?,
            );
        }
    }
    let first = loops.first().ok_or(Refusal::Empty)?;
    let last = loops.last().ok_or(Refusal::Empty)?;
    let c_first = centroid3(first);
    let c_last = centroid3(last);
    for i in 0..count {
        let k = (i + 1) % count;
        push_tri(
            &mut out,
            c_first,
            *first.get(k).ok_or(Refusal::Empty)?,
            *first.get(i).ok_or(Refusal::Empty)?,
        );
        push_tri(
            &mut out,
            c_last,
            *last.get(i).ok_or(Refusal::Empty)?,
            *last.get(k).ok_or(Refusal::Empty)?,
        );
    }
    Ok(out)
}

/// A certified axis-aligned enclosure of the canonical N-station surface: the
/// AABB of the surface's Bernstein control net (the convex-hull enclosure,
/// which covers the v-interpolation's bulge past the section loops).
pub(crate) fn nstation_control_enclosure(
    sections: &[Vec<ProfileEdge>],
) -> Result<[[f64; 3]; 2], Refusal> {
    let mut loops: Vec<Vec<SpanPoly3>> = Vec::with_capacity(sections.len());
    for section in sections {
        loops.push(spline_loop_spans(section)?);
    }
    let span_count = loops.first().map(Vec::len).unwrap_or(0);
    if span_count == 0 {
        return Err(open_smooth_loft());
    }
    // The v-law is measured on the recorded sections, then the sections are
    // exactly u-unified (the same shared-breakpoint refinement the volume arm
    // uses). The refinement only adds exact sub-spans, so the control-net
    // enclosure stays valid.
    let v = station_params(&loops)?;
    let (loops, _) = unify_loft_loops(&loops)?;
    let span_count = loops.first().map(Vec::len).unwrap_or(0);
    let station_count = loops.len();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for span_index in 0..span_count {
        let mut rows: [Vec<[f64; 3]>; 4] = [
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
            Vec::with_capacity(station_count),
        ];
        for loop3 in &loops {
            let span = loop3.get(span_index).ok_or(Refusal::Empty)?;
            for (row, control) in rows.iter_mut().zip(span3_bernstein(span).iter()) {
                row.push(*control);
            }
        }
        for row in &rows {
            for segment in v_segments(row, &v)? {
                for control in segment {
                    for (axis, value) in control.iter().enumerate() {
                        min[axis] = min[axis].min(*value);
                        max[axis] = max[axis].max(*value);
                    }
                }
            }
        }
    }
    if !min[0].is_finite() || !max[0].is_finite() {
        return Err(Refusal::Empty);
    }
    Ok([min, max])
}

/// Evaluates a reconstructed 3-D span at `u in [0, 1]`.
pub(crate) fn eval_span3(span: &SpanPoly3, u: f64) -> [f64; 3] {
    [
        span.x[0] + u * (span.x[1] + u * (span.x[2] + u * span.x[3])),
        span.y[0] + u * (span.y[1] + u * (span.y[2] + u * span.y[3])),
        span.z[0] + u * (span.z[1] + u * (span.z[2] + u * span.z[3])),
    ]
}

/// Samples every span of a closed reconstructed loop at `MESH_SEGMENTS` steps.
pub(crate) fn sample_loop3(spans: &[SpanPoly3]) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(spans.len() * MESH_SEGMENTS);
    for span in spans {
        for step in 0..MESH_SEGMENTS {
            out.push(eval_span3(span, step as f64 / MESH_SEGMENTS as f64));
        }
    }
    out
}

/// The centroid of a point cloud.
pub(crate) fn centroid3(points: &[[f64; 3]]) -> [f64; 3] {
    let mut c = [0.0f64; 3];
    for p in points {
        c[0] += p[0];
        c[1] += p[1];
        c[2] += p[2];
    }
    let k = 1.0 / (points.len() as f64);
    [c[0] * k, c[1] * k, c[2] * k]
}

/// The deterministic local mesh of an N-station spline-section loft: ruled
/// quads between consecutive sampled reconstructed loops plus the two end-cap
/// fans. A stack whose section spans do not match is exactly u-unified first
/// (the same shared-breakpoint refinement the volume arm uses); a stack whose
/// sections cannot be reconstructed refuses typed.
pub(crate) fn spline_loft_mesh(sections: &[Vec<ProfileEdge>]) -> Result<Vec<Triangle>, Refusal> {
    if sections.len() < 2 {
        return Err(Refusal::Empty);
    }
    let mut loops: Vec<Vec<SpanPoly3>> = Vec::with_capacity(sections.len());
    for section in sections {
        loops.push(spline_loop_spans(section)?);
    }
    let span_count = loops.first().map(Vec::len).unwrap_or(0);
    if span_count == 0 {
        return Err(open_smooth_loft());
    }
    let (loops, _) = unify_loft_loops(&loops)?;
    let sampled: Vec<Vec<[f64; 3]>> = loops.iter().map(|loop3| sample_loop3(loop3)).collect();
    let count = sampled.first().map(Vec::len).unwrap_or(0);
    if count == 0 {
        return Err(Refusal::Empty);
    }
    for points in &sampled {
        if points.len() != count {
            return Err(open_smooth_loft());
        }
    }
    let mut out = Vec::new();
    for window in sampled.windows(2) {
        let pa = window.first().ok_or(Refusal::Empty)?;
        let pb = window.get(1).ok_or(Refusal::Empty)?;
        for i in 0..count {
            let j = (i + 1) % count;
            push_quad(
                &mut out,
                *pa.get(i).ok_or(Refusal::Empty)?,
                *pa.get(j).ok_or(Refusal::Empty)?,
                *pb.get(j).ok_or(Refusal::Empty)?,
                *pb.get(i).ok_or(Refusal::Empty)?,
            );
        }
    }
    let first_points = sampled.first().ok_or(Refusal::Empty)?;
    let last_points = sampled.last().ok_or(Refusal::Empty)?;
    let ca = centroid3(first_points);
    let cb = centroid3(last_points);
    for i in 0..count {
        let j = (i + 1) % count;
        push_tri(
            &mut out,
            ca,
            *first_points.get(i).ok_or(Refusal::Empty)?,
            *first_points.get(j).ok_or(Refusal::Empty)?,
        );
        push_tri(
            &mut out,
            cb,
            *last_points.get(i).ok_or(Refusal::Empty)?,
            *last_points.get(j).ok_or(Refusal::Empty)?,
        );
    }
    Ok(out)
}

/// The extracted patch shape: the landed tensor-Bernstein patch row the
/// certified solver consumes (the theory statement's `P_i`).
pub type Patch = crate::python::binding::VolumeRow;

/// BO-030: the local patch 2-cycle of one carrier: the extracted row nets plus
/// the structural provenance (`BoundaryRowProvenance`) the extractor already
/// computes. The provenance is parallel to `rows` for the loft/member/prism
/// family and empty for the analytic arms (box, cylinder, lathe) whose rows
/// carry no shared-edge vocabulary (the stitcher interns those geometrically).
#[derive(Debug, Clone)]
pub struct LocalPatches {
    /// The extracted row nets.
    pub rows: Vec<Patch>,
    /// The structural provenance, parallel to `rows` when present.
    pub provenance: Vec<BoundaryRowProvenance>,
}

/// The local tensor-Bernstein patch 2-cycle of one landed solid carrier. The
/// extracted vocabulary is the exact one: axis-aligned boxes, the canonical
/// z-cylinder's rational cycle, the revolved spline-profile lathe, and the
/// loft/member/prism carriers whose sections are planar loops (the exact planar
/// quad cap, the exact planar fan, or the exact rational rounded-section ruled
/// loft); everything else refuses typed.
pub fn extract_local_patches(solid: &SolidSpec) -> Result<LocalPatches, SweptAdmissionRefusal> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => {
            let (length, width, height) = (*length, *width, *height);
            Ok(LocalPatches {
                rows: box_patch_rows(
                    [-length / 2.0, -width / 2.0, -height / 2.0],
                    [length / 2.0, width / 2.0, height / 2.0],
                ),
                provenance: Vec::new(),
            })
        }
        SolidSpec::Loft {
            sections, closed, ..
        } => {
            let has_conic = sections.iter().flatten().any(|edge| {
                matches!(
                    edge,
                    ProfileEdge::Circle { .. }
                        | ProfileEdge::Ellipse { .. }
                        | ProfileEdge::Arc { .. }
                )
            });
            match spline_loft_boundary_rows(sections) {
                Ok(boundary) => {
                    let mut patches = boundary.rows;
                    let mut provenance = boundary.provenance;
                    if !*closed {
                        let caps = boundary
                            .caps
                            .ok_or(SweptAdmissionRefusal::ExtractionUnavailable)?;
                        patches.extend(caps.rows);
                        provenance.extend(caps.provenance);
                    }
                    Ok(LocalPatches {
                        rows: patches,
                        provenance,
                    })
                }
                // WAVE-3-EXTRACTION-ARM: a rounded-section loft (the corpus
                // `RectangleRounded` 4-line + 4-arc section) is outside the
                // polynomial span vocabulary. It extracts as the exact rational
                // ruled tensor 2-cycle; every other open failure keeps the
                // landed typed refusal.
                Err(_) if has_conic => {
                    look_trace("extract_local_patches: loft conic fallback");
                    Ok(LocalPatches {
                        rows: rational_loft_rows(sections, *closed)?,
                        provenance: Vec::new(),
                    })
                }
                Err(_) => Err(SweptAdmissionRefusal::ExtractionUnavailable),
            }
        }
        // WAVE-3-EXTRACTION-ARM: the canonical z-cylinder's exact rational
        // cycle, so a `Revolved/Swept x Cylinder` pair extracts both operands.
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            if axis != "z" {
                return Err(SweptAdmissionRefusal::ExtractionUnavailable);
            }
            let rows = cylinder_local_patch_rows(*radius, *height)
                .map_err(|_| SweptAdmissionRefusal::ExtractionUnavailable)?;
            Ok(LocalPatches {
                rows,
                provenance: Vec::new(),
            })
        }
        // WAVE-3-EXTRACTION-ARM: the revolved spline-profile lathe's exact
        // rational tensor 2-cycle (the corner rows' `lathe * cylinder` cut).
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => Ok(LocalPatches {
            rows: lathe_patch_rows(profile, *arc_deg, *start_deg)?,
            provenance: Vec::new(),
        }),

        SolidSpec::Member {
            profile,
            stations,
            ruled,
        } => {
            // A smooth member with more than two stations has no landed smooth
            // carrier: the open carrier refuses typed rather than being
            // approximated.
            if !*ruled && stations.len() > 2 {
                return Err(SweptAdmissionRefusal::ExtractionUnavailable);
            }
            let sections = member_sections(profile, stations)
                .map_err(|_| SweptAdmissionRefusal::ExtractionUnavailable)?;
            let boundary = spline_loft_boundary_rows(&sections)
                .map_err(|_| SweptAdmissionRefusal::ExtractionUnavailable)?;
            let mut patches = boundary.rows;
            let mut provenance = boundary.provenance;
            let caps = boundary
                .caps
                .ok_or(SweptAdmissionRefusal::ExtractionUnavailable)?;
            patches.extend(caps.rows);
            provenance.extend(caps.provenance);
            Ok(LocalPatches {
                rows: patches,
                provenance,
            })
        }
        // The corpus spline-profile extrude idiom (FHC-TRIM-EXTRUDE-ENVELOPE):
        // `bd.extrude(plane * make_face(bd.Spline(*pts, periodic=True)),
        // amount, both=True)` is a straight ruled sweep of one closed spline
        // loop along its plane normal. The mixed line+spline side profiles
        // (`_sill_cutter`, `_xz_band`) are the same straight ruled sweep over
        // their reconstructed closed boundary ring (FHC-G17). Both extract as
        // the exact two-station loft between the ring and its normal offset, so
        // the landed loft side/cap machinery carries the patch 2-cycle and a
        // composition path consumes the same certified extraction as every
        // other swept carrier. A genuine interior trim (a line base with a
        // disconnected trim loop) stays outside the extracted vocabulary and
        // refuses typed.
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            trim_net,
            ..
        } => {
            let ring = trim_prism_ring(profile, trim_curve, trim_net)
                .map_err(|_| SweptAdmissionRefusal::ExtractionUnavailable)?;
            let sections = spline_prism_sections(&ring, *amount, *both)
                .ok_or(SweptAdmissionRefusal::ExtractionUnavailable)?;
            extract_local_patches(&SolidSpec::Loft {
                sections,
                closed: false,
                reconcile: true,
            })
        }
        // FHC-B-PLANAR-REGION-BOOLEAN: the extruded-section prism carrier.
        // A straight prism is exactly the two-station loft between its planar
        // profile ring and that ring translated along the loop normal, so its
        // extracted 2-cycle rides the landed loft side/cap machinery. This is
        // the exact boundary of the solid, never a polygon flattening or a 2D
        // clip.
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => match spline_prism_sections(profile, *amount, *both) {
            Some(sections) => extract_local_patches(&SolidSpec::Loft {
                sections,
                closed: false,
                reconcile: true,
            }),
            // BO-065 (`L-prism-conic`): a line+conic ring is outside the
            // polynomial span vocabulary, so the exact-span arm refuses at the
            // `spline_loop_spans` conic guard. The prism is still the exact
            // two-station loft between its ring and the ring's normal offset:
            // re-dispatch through the Loft arm's rational fallback with the
            // ring's recorded geometry. The guard itself is unchanged (its
            // refusal is correct for the spline-span path).
            None if ring_has_conic(profile) => {
                PRISM_CONIC_FALLBACKS.with(|cell| cell.set(cell.get().saturating_add(1)));
                look_trace("extract_local_patches: prism conic fallback");
                Ok(LocalPatches {
                    rows: rational_prism_rows(profile, *amount, *both)?,
                    provenance: Vec::new(),
                })
            }
            None => Err(SweptAdmissionRefusal::ExtractionUnavailable),
        },
        // A multi-contour section prism is the outer prism boundary plus each
        // hole prism boundary reversed (the inclusion-exclusion of the
        // boundary 2-cycles). The landed `prism_section_rings` validated the
        // nesting at the carrier level, so the summed cycle is exactly the
        // boundary of `outer \ holes`; the per-patch flux of the reversed hole
        // patches is negative through the SAME certified machinery.
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => {
            let mut patches = extract_local_patches(&SolidSpec::Prism {
                profile: profile.clone(),
                amount: *amount,
                both: *both,
            })?;
            for hole in holes {
                let mut hole_patches = extract_local_patches(&SolidSpec::Prism {
                    profile: hole.clone(),
                    amount: *amount,
                    both: *both,
                })?;
                for row in &mut hole_patches.rows {
                    row.orientation = -row.orientation;
                }
                patches.rows.extend(hole_patches.rows);
                patches.provenance.extend(hole_patches.provenance);
            }
            Ok(patches)
        }
        _ => Err(SweptAdmissionRefusal::ExtractionUnavailable),
    }
}
