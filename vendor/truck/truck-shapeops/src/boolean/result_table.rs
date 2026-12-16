#![deny(clippy::unwrap_used)]
#![allow(missing_docs)]

//! Persistent Result-Level Identity Table (Step 3 P0c).
//!
//! Captures the exact carriers, logical edges, logical faces, stable content-
//! addressed identities, revision stamp, and atomic replacement transaction on
//! top of an assembled [`LeafBoundary`]. Selection queries (P1) and analytic
//! boundary rewrites (P2–P5) read and publish revisions of this table without
//! establishing a secondary topology or rediscovering authored contacts.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::contact_witness::ContactWitness;
use super::incidence::{centroid_diameter, local_span, ArithmeticBound};
use super::nary::{
    assembled_carriers, CarrierClass, CarrierProjection, FaceProvenance, LeafBoundary,
    LeafFaceInput, LeafSolid, RationalNet,
};
use super::nassemble::homology_passes;

const CARRIER_FIT_RATIO: f64 = 1.0e-5; // H-3: dimensionless surface/edge carrier fit ratio
const PLANAR_FIT_RATIO: f64 = 1.0e-7; // H-3: dimensionless face planarity deviation ratio
const UV_INVERT_RATIO: f64 = 1.0e-4; // H-3: dimensionless net UV inversion residual ratio
const NET_RESIDUAL_RATIO: f64 = 1.0e-12; // H-3: dimensionless Gauss-Newton convergence ratio
const MIN_EXTENT: f64 = 1.0e-12; // H-3: minimum non-zero extent floor

fn vertices_centroid(pts: &[[f64; 3]]) -> [f64; 3] {
    if pts.is_empty() {
        return [0.0; 3];
    }
    let n = pts.len() as f64;
    let mut sum = [0.0; 3];
    for p in pts {
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn table_scale_ref(verts: &[[f64; 3]]) -> f64 {
    let extent = centroid_diameter(verts.iter())
        .filter(|e| *e > 0.0)
        .unwrap_or(1.0);
    let arith = ArithmeticBound::of_coords(verts).as_f64();
    extent.max(arith)
}

fn net_span_and_arith(net: &RationalNet) -> (f64, f64) {
    let pts = net.points();
    let span = centroid_diameter(pts.iter())
        .filter(|s| *s > 0.0)
        .unwrap_or_else(|| local_span(pts));
    let arith = ArithmeticBound::of_coords(pts).as_f64();
    (span, arith)
}

/// Stable identity of a vertex in a [`ResultTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VertexId(pub u64);

/// Stable identity of a face (or logical smooth face group) in a [`ResultTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub u64);

/// Stable identity of a logical edge in a [`ResultTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdgeId(pub u64);

/// Replayable manifest-backed edge handle (Step 3 §3).
///
/// Identifies an active restriction of an authoritative edge class by its
/// incident logical face pair and canonical restriction ordinal rather than by
/// positional array index or coordinate proximity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdgeHandle {
    /// Lower logical face id of the incident face pair.
    pub face_a: FaceId,
    /// Higher logical face id of the incident face pair.
    pub face_b: FaceId,
    /// Disconnected restriction ordinal along the carrier pair (0 for unique).
    pub restriction: u32,
    /// Content-addressed edge id within the originating revision.
    pub id: EdgeId,
}

/// Replayable handle for a logical face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceHandle {
    /// Logical face group id.
    pub id: FaceId,
}

/// Topological invariants of a [`ResultTable`]'s boundary complex and its
/// manifold normalization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopologySummary {
    /// Edge-connected boundary shells.
    pub shells: usize,
    /// Topological connected components (union across both shared edges and
    /// shared vertices; `< shells` when shells touch at pinch vertices).
    pub components: usize,
    /// Global Euler characteristic `chi(X) = V - E + sum_f (1 - H_f)` of the
    /// boundary complex with pinch identifications retained.
    pub euler_characteristic: i64,
    /// Normalized Euler characteristic `chi(X_tilde) = V_unpinched - E + sum_f (1 - H_f)`
    /// after separating certified multi-cycle vertex umbrellas. Satisfies
    /// `chi(X) = chi(X_tilde) - pinch_vertices` on regular vertex-pinched complexes.
    pub normalized_euler_characteristic: i64,
    /// Undirected boundary edges with half-edge use count `== 1`.
    pub open_edges: usize,
    /// Undirected edges violating closed orientable 2-manifoldness (`uses > 2`
    /// or `uses == 2` with mismatched orientation).
    pub nonmanifold_edges: usize,
    /// Extra vertex umbrellas beyond 1 across all used vertices (`sum_v (k_v - 1)`):
    /// `0` iff strictly vertex-manifold.
    pub pinch_vertices: usize,
    /// Vertices whose link graph is NOT a disjoint union of oriented simple
    /// cycles (e.g. open fan, branching vertex, or 2-gon self-loop).
    pub irregular_vertex_links: usize,
}

/// Local convexity of an edge derived from the two incident faces' outward normals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeConvexity {
    /// Outer corner (material interior dihedral angle < pi).
    Convex,
    /// Inner corner (material interior dihedral angle > pi).
    Concave,
    /// Tangent / smooth seam (dihedral angle ~ pi).
    Smooth,
    /// Indeterminate (degenerate or uncarried face).
    Unknown,
}

/// Exact analytic or rational surface carrier of a result face.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceCarrier {
    /// Exact plane with outward unit normal and right-handed in-plane basis.
    Plane {
        origin: [f64; 3],
        normal: [f64; 3],
        u_axis: [f64; 3],
        v_axis: [f64; 3],
    },
    /// Exact right circular cylinder (`outward_radial = true` for boss, `false` for bore).
    Cylinder {
        origin: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        outward_radial: bool,
        net: Option<RationalNet>,
    },
    /// Exact circular cone.
    Cone {
        apex: [f64; 3],
        axis: [f64; 3],
        half_angle: f64,
        outward_radial: bool,
        net: Option<RationalNet>,
    },
    /// Exact sphere.
    Sphere {
        center: [f64; 3],
        radius: f64,
        outward_radial: bool,
        net: Option<RationalNet>,
    },
    /// Exact torus.
    Torus {
        center: [f64; 3],
        axis: [f64; 3],
        major_radius: f64,
        minor_radius: f64,
        outward_radial: bool,
        net: Option<RationalNet>,
    },
    /// General exact rational tensor-product B-spline patch.
    Rational { net: RationalNet },
    /// Faceted / uncarried face.
    Faceted,
}

impl FaceCarrier {
    /// The build123d-compatible geometry type name.
    pub fn geom_type_name(&self) -> &'static str {
        match self {
            Self::Plane { .. } => "PLANE",
            Self::Cylinder { .. } => "CYLINDER",
            Self::Cone { .. } => "CONE",
            Self::Sphere { .. } => "SPHERE",
            Self::Torus { .. } => "TORUS",
            Self::Rational { .. } => "BSPLINE",
            Self::Faceted => "OTHER",
        }
    }

    /// Outward unit normal at a point `p` on the carrier, when analytic.
    pub fn outward_normal_at(&self, p: [f64; 3]) -> Option<[f64; 3]> {
        match self {
            Self::Plane { normal, .. } => Some(*normal),
            Self::Cylinder {
                origin,
                axis,
                outward_radial,
                ..
            } => {
                let rel = sub(p, *origin);
                let h = dot(rel, *axis);
                let rad = sub(rel, scale(*axis, h));
                let n = normalize(rad)?;
                Some(if *outward_radial { n } else { neg(n) })
            }
            Self::Sphere {
                center,
                outward_radial,
                ..
            } => {
                let n = normalize(sub(p, *center))?;
                Some(if *outward_radial { n } else { neg(n) })
            }
            Self::Torus {
                center,
                axis,
                major_radius,
                outward_radial,
                ..
            } => {
                let rel = sub(p, *center);
                let h = dot(rel, *axis);
                let radial = sub(rel, scale(*axis, h));
                let r_hat = normalize(radial)?;
                let tube_center = add(*center, scale(r_hat, *major_radius));
                let n = normalize(sub(p, tube_center))?;
                Some(if *outward_radial { n } else { neg(n) })
            }
            Self::Cone {
                apex,
                axis,
                half_angle,
                outward_radial,
                ..
            } => {
                let rel = sub(p, *apex);
                let h = dot(rel, *axis);
                let rad = sub(rel, scale(*axis, h));
                let r_hat = normalize(rad)?;
                let sign_a = if h >= 0.0 { 1.0 } else { -1.0 };
                let n = normalize(add(
                    scale(r_hat, half_angle.cos()),
                    scale(*axis, -sign_a * half_angle.sin()),
                ))?;
                Some(if *outward_radial { n } else { neg(n) })
            }
            Self::Rational { net } => {
                // The face loop's turning in its chart orients `S_u x S_v`,
                // as the volume integral does.
                let uv = net.loop_uv();
                let m = uv.len();
                let area: f64 = (0..m)
                    .map(|k| uv[k][0] * uv[(k + 1) % m][1] - uv[(k + 1) % m][0] * uv[k][1])
                    .sum();
                if area == 0.0 || !area.is_finite() {
                    return None;
                }
                let at = closest_uv_on_net(net, p)?;
                let (_, su, sv) = net.eval_jet_uv(at)?;
                normalize(scale(cross(su, sv), area.signum()))
            }
            Self::Faceted => None,
        }
    }

    /// Returns the attached rational net, when present.
    pub fn rational_net(&self) -> Option<&RationalNet> {
        match self {
            Self::Cylinder { net, .. }
            | Self::Cone { net, .. }
            | Self::Sphere { net, .. }
            | Self::Torus { net, .. } => net.as_ref(),
            Self::Rational { net } => Some(net),
            Self::Plane { .. } | Self::Faceted => None,
        }
    }

    fn anchor_point(&self) -> Option<[f64; 3]> {
        match self {
            Self::Plane { origin, .. } | Self::Cylinder { origin, .. } => Some(*origin),
            Self::Sphere { center, .. } | Self::Torus { center, .. } => Some(*center),
            Self::Cone { apex, .. } => Some(*apex),
            Self::Rational { .. } | Self::Faceted => None,
        }
    }

    /// Whether two carriers describe the exact same smooth analytic surface
    /// (with matching orientation) so an internal seam between them is artificial.
    pub fn same_smooth_surface(&self, other: &Self, scale_ref: f64) -> bool {
        let arith = match (self.anchor_point(), other.anchor_point()) {
            (Some(a), Some(b)) => ArithmeticBound::of_coords(&[a, b]).as_f64(),
            _ => 0.0,
        };
        let tol = (CARRIER_FIT_RATIO * scale_ref.max(MIN_EXTENT)).max(arith);
        match (self, other) {
            (
                Self::Plane {
                    origin: o1,
                    normal: n1,
                    ..
                },
                Self::Plane {
                    origin: o2,
                    normal: n2,
                    ..
                },
            ) => dot(*n1, *n2) > 1.0 - 1.0e-7 && dot(sub(*o2, *o1), *n1).abs() <= tol,
            (
                Self::Cylinder {
                    origin: o1,
                    axis: a1,
                    radius: r1,
                    outward_radial: out1,
                    ..
                },
                Self::Cylinder {
                    origin: o2,
                    axis: a2,
                    radius: r2,
                    outward_radial: out2,
                    ..
                },
            ) => {
                if out1 != out2 || (r1 - r2).abs() > tol || dot(*a1, *a2).abs() < 1.0 - 1.0e-7 {
                    return false;
                }
                let rel = sub(*o2, *o1);
                let perp = sub(rel, scale(*a1, dot(rel, *a1)));
                norm(perp) <= tol
            }
            (
                Self::Sphere {
                    center: c1,
                    radius: r1,
                    outward_radial: out1,
                    ..
                },
                Self::Sphere {
                    center: c2,
                    radius: r2,
                    outward_radial: out2,
                    ..
                },
            ) => out1 == out2 && (r1 - r2).abs() <= tol && norm(sub(*c2, *c1)) <= tol,
            (
                Self::Torus {
                    center: c1,
                    axis: a1,
                    major_radius: maj1,
                    minor_radius: min1,
                    outward_radial: out1,
                    ..
                },
                Self::Torus {
                    center: c2,
                    axis: a2,
                    major_radius: maj2,
                    minor_radius: min2,
                    outward_radial: out2,
                    ..
                },
            ) => {
                out1 == out2
                    && (maj1 - maj2).abs() <= tol
                    && (min1 - min2).abs() <= tol
                    && dot(*a1, *a2).abs() >= 1.0 - 1.0e-7
                    && norm(sub(*c2, *c1)) <= tol
            }
            (
                Self::Cone {
                    apex: p1,
                    axis: a1,
                    half_angle: h1,
                    outward_radial: out1,
                    ..
                },
                Self::Cone {
                    apex: p2,
                    axis: a2,
                    half_angle: h2,
                    outward_radial: out2,
                    ..
                },
            ) => {
                out1 == out2
                    && (h1 - h2).abs() <= 1.0e-9
                    && dot(*a1, *a2) >= 1.0 - 1.0e-7
                    && norm(sub(*p2, *p1)) <= tol
            }
            _ => false,
        }
    }
}

/// Exact geometric carrier of a logical edge.
#[derive(Clone, Debug, PartialEq)]
pub enum EdgeCarrier {
    /// Straight segment from `a` to `b`.
    Line { a: [f64; 3], b: [f64; 3] },
    /// Circular arc or full periodic circle.
    Circle {
        center: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        start: [f64; 3],
        end: [f64; 3],
        periodic: bool,
    },
    /// General curve restriction represented by its ordered boundary vertices.
    Polyline { points: Vec<[f64; 3]> },
}

impl EdgeCarrier {
    /// The build123d-compatible geometry type name.
    pub fn geom_type_name(&self) -> &'static str {
        match self {
            Self::Line { .. } => "LINE",
            Self::Circle { .. } => "CIRCLE",
            Self::Polyline { .. } => "BSPLINE",
        }
    }

    /// Exact arc length of this edge carrier.
    pub fn length(&self) -> f64 {
        match self {
            Self::Line { a, b } => norm(sub(*b, *a)),
            Self::Circle {
                center,
                axis,
                radius,
                start,
                end,
                periodic,
            } => {
                if *periodic {
                    std::f64::consts::TAU * *radius
                } else {
                    let u = normalize(sub(*start, *center)).unwrap_or([1.0, 0.0, 0.0]);
                    let v = normalize(sub(*end, *center)).unwrap_or([1.0, 0.0, 0.0]);
                    let c = dot(u, v).clamp(-1.0, 1.0);
                    let s = dot(cross(u, v), *axis);
                    let mut ang = s.atan2(c);
                    if ang <= 0.0 {
                        ang += std::f64::consts::TAU;
                    }
                    ang * *radius
                }
            }
            Self::Polyline { points } => points.windows(2).map(|w| norm(sub(w[1], w[0]))).sum(),
        }
    }

    /// Midpoint / centre point of this edge carrier.
    pub fn center(&self) -> [f64; 3] {
        match self {
            Self::Line { a, b } => [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ],
            Self::Circle { center, .. } => *center,
            Self::Polyline { points } => {
                if points.is_empty() {
                    [0.0; 3]
                } else {
                    let n = points.len() as f64;
                    let s = points.iter().fold([0.0; 3], |acc, p| add(acc, *p));
                    scale(s, 1.0 / n)
                }
            }
        }
    }

    /// Unit direction vector for a straight edge, or `None` for curved edges.
    pub fn direction(&self) -> Option<[f64; 3]> {
        match self {
            Self::Line { a, b } => normalize(sub(*b, *a)),
            Self::Circle { .. } | Self::Polyline { .. } => None,
        }
    }

    /// Radius for a circle edge, or `None`.
    pub fn radius(&self) -> Option<f64> {
        match self {
            Self::Circle { radius, .. } => Some(*radius),
            Self::Line { .. } | Self::Polyline { .. } => None,
        }
    }
}

/// One vertex entry in a [`ResultTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct ResultVertex {
    pub id: VertexId,
    pub point: [f64; 3],
}

/// One topological face entry in a [`ResultTable`], 1-to-1 aligned with the
/// underlying [`LeafBoundary`]'s faces.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultFace {
    /// Stable topological face identity.
    pub id: FaceId,
    /// Logical face identity (shared by smooth multi-patch carriers such as
    /// quarter-cylinder bands belonging to one cylinder).
    pub group_id: FaceId,
    /// Exact surface carrier of this face.
    pub carrier: FaceCarrier,
    /// Outer vertex loop (indices into `ResultTable::vertices`).
    pub outer: Vec<usize>,
    /// Interior hole loops (indices into `ResultTable::vertices`).
    pub holes: Vec<Vec<usize>>,
    /// Source leaf/face provenance when derived from R6 assembly.
    pub provenance: Option<FaceProvenance>,
    /// Exact surface area of this face patch.
    pub area: f64,
    /// Representative centroid on the face.
    pub centroid: [f64; 3],
}

/// One logical edge entry in a [`ResultTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct ResultEdge {
    pub id: EdgeId,
    pub handle: EdgeHandle,
    /// Representative topological face traversing the chain forward.
    pub face_left: usize,
    /// Representative topological face traversing the chain backward.
    pub face_right: usize,
    /// Logical face group ids on left and right.
    pub face_group_left: FaceId,
    pub face_group_right: FaceId,
    /// Ordered vertex indices along this logical edge (`chain.len() >= 2`).
    /// For a periodic circle, `chain.first() == chain.last()`.
    pub chain: Vec<usize>,
    /// Exact `(face_left, face_right)` topological face pair for each segment
    /// `(chain[k], chain[k + 1])`.
    pub segment_faces: Vec<(usize, usize)>,
    /// Whether this edge is closed / periodic.
    pub periodic: bool,
    /// Exact geometric carrier of this edge.
    pub carrier: EdgeCarrier,
    /// Local convexity derived from the two incident outward normals.
    pub convexity: EdgeConvexity,
    /// Interior dihedral angle in radians (`(0, pi)` convex, `(pi, 2*pi)` concave).
    pub dihedral: f64,
    /// True for smooth parameterization seams / chord stations excluded from
    /// logical selection.
    pub is_artificial: bool,
}

/// Logical face summary aggregating smooth patches that share a `group_id`.
#[derive(Clone, Debug, PartialEq)]
pub struct LogicalFaceView {
    pub id: FaceId,
    pub geom_type: &'static str,
    pub center: [f64; 3],
    pub normal: Option<[f64; 3]>,
    pub axis: Option<[f64; 3]>,
    pub radius: Option<f64>,
    pub area: f64,
    pub patch_indices: Vec<usize>,
    pub edge_ids: Vec<EdgeId>,
}

/// One face replacement descriptor fed to [`ResultTable::replace_faces`].
#[derive(Clone, Debug)]
pub struct FacePatchSpec {
    /// Stable face id (reuse an existing `FaceId` for trimmed surviving faces,
    /// or mint a new deterministic `FaceId` for newly authored blend faces).
    pub id: FaceId,
    /// Logical face group id (usually equal to `id` for new faces, or shared
    /// across multi-patch smooth blend rings).
    pub group_id: FaceId,
    pub carrier: FaceCarrier,
    pub outer: Vec<usize>,
    pub holes: Vec<Vec<usize>>,
    pub provenance: Option<FaceProvenance>,
}

/// Persistent, immutable, revision-stamped result-level identity table (P0c).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultTable {
    revision: u64,
    vertices: Vec<ResultVertex>,
    faces: Vec<ResultFace>,
    edges: Vec<ResultEdge>,
    boundary: LeafBoundary,
    /// Restricted contact propositions valid on this revision.
    witnesses: Vec<ContactWitness>,
}

/// Minimal per-face source metadata extracted from R1 `leaves` during R6 so
/// [`ResultTable::from_assembly_with_hints`] can run lazily on first
/// [`super::nary::Realized::result_table`] access.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFaceHint {
    /// Source leaf witness digest (`0` if absent).
    pub leaf_witness: u64,
    /// Source face rational net (cloned only when the assembled face lacks one).
    pub net: Option<RationalNet>,
    /// Source face planar frame (cloned only when the assembled face lacks one).
    pub proj: Option<CarrierProjection>,
}

impl ResultTable {
    /// Captures the minimal per-face source hints needed by
    /// [`Self::from_assembly_with_hints`] without retaining full [`LeafSolid`]s.
    pub fn capture_source_hints(
        leaves: Option<&[LeafSolid]>,
        boundary: &LeafBoundary,
        provenance: &[FaceProvenance],
    ) -> Vec<SourceFaceHint> {
        boundary
            .faces()
            .iter()
            .enumerate()
            .map(|(fi, face)| {
                let prov = provenance.get(fi).copied();
                let src_leaf = prov.and_then(|p| leaves.and_then(|ls| ls.get(p.source_leaf())));
                let src_face = prov.and_then(|p| {
                    src_leaf.and_then(|l| l.boundary().faces().get(p.source_face() as usize))
                });
                let leaf_witness = src_leaf.map(|l| l.witness()).unwrap_or(0);
                let net = if face.net().is_none() {
                    src_face.and_then(|sf| sf.net().cloned())
                } else {
                    None
                };
                let proj = if face.span_uv_domain().is_none() {
                    src_face.and_then(|sf| sf.span_uv_domain())
                } else {
                    None
                };
                SourceFaceHint {
                    leaf_witness,
                    net,
                    proj,
                }
            })
            .collect()
    }

    /// Builds a revision-0 [`ResultTable`] directly from an assembled R6
    /// [`LeafBoundary`], its aligned [`FaceProvenance`], and the input leaves.
    pub fn from_assembly(
        leaves: Option<&[LeafSolid]>,
        boundary: &LeafBoundary,
        provenance: &[FaceProvenance],
    ) -> Self {
        let hints = Self::capture_source_hints(leaves, boundary, provenance);
        Self::from_assembly_with_hints(boundary, provenance, &hints)
    }

    /// Builds a revision-0 [`ResultTable`] from an assembled R6 [`LeafBoundary`],
    /// its aligned [`FaceProvenance`], and pre-captured [`SourceFaceHint`]s.
    pub fn from_assembly_with_hints(
        boundary: &LeafBoundary,
        provenance: &[FaceProvenance],
        hints: &[SourceFaceHint],
    ) -> Self {
        let raw_verts = boundary.vertices();
        let scale_ref = table_scale_ref(raw_verts);

        let vertices: Vec<ResultVertex> = raw_verts
            .iter()
            .enumerate()
            .map(|(i, &point)| ResultVertex {
                id: VertexId(hash_vertex(0, i as u64, point)),
                point,
            })
            .collect();

        let mut face_carriers: Vec<FaceCarrier> = Vec::with_capacity(boundary.faces().len());
        let mut face_ids: Vec<FaceId> = Vec::with_capacity(boundary.faces().len());
        let mut src_counts: HashMap<(usize, u32), u32> = HashMap::new();

        for (fi, face) in boundary.faces().iter().enumerate() {
            let prov = provenance.get(fi).copied();
            let hint = hints.get(fi);
            let src_leaf_witness = hint.map(|h| h.leaf_witness).unwrap_or(0);

            let carrier = classify_face_carrier(
                raw_verts,
                face,
                hint.and_then(|h| h.net.as_ref()),
                hint.and_then(|h| h.proj),
                scale_ref,
            );
            let ord = if let Some(p) = prov {
                let entry = src_counts
                    .entry((p.source_leaf(), p.source_face()))
                    .or_insert(0);
                let o = *entry;
                *entry += 1;
                o
            } else {
                fi as u32
            };
            let fid = if let Some(p) = prov {
                FaceId(hash_face_provenance(src_leaf_witness, p.source_face(), ord))
            } else {
                FaceId(hash_face_geometry(fi as u64, raw_verts, face.outer_loop()))
            };
            face_carriers.push(carrier);
            face_ids.push(fid);
        }

        // Group adjacent topological faces that lie on the exact same smooth
        // analytic surface (e.g., 4 quarter-cylinder patches of one cylinder).
        let source_leaves: Vec<Option<usize>> = (0..boundary.faces().len())
            .map(|fi| provenance.get(fi).copied().map(|p| p.source_leaf()))
            .collect();
        let group_ids = assign_smooth_face_groups(
            boundary.faces(),
            boundary.vertices(),
            &face_carriers,
            &face_ids,
            &source_leaves,
            scale_ref,
        );

        let mut faces: Vec<ResultFace> = Vec::with_capacity(boundary.faces().len());
        for (fi, face) in boundary.faces().iter().enumerate() {
            let (area, centroid) = face_area_and_centroid(
                raw_verts,
                face.outer_loop(),
                face.holes(),
                &face_carriers[fi],
            );
            faces.push(ResultFace {
                id: face_ids[fi],
                group_id: group_ids[fi],
                carrier: face_carriers[fi].clone(),
                outer: face.outer_loop().to_vec(),
                holes: face.holes().to_vec(),
                provenance: provenance.get(fi).copied(),
                area,
                centroid,
            });
        }

        // Coplanar planar-face quotient: merges adjacent split coplanar planar
        // faces (e.g. cylinder pie-slice caps, DCEL hole-cut planar halves, or
        // coplanar faces of a box union) into canonical multi-loop planar faces
        // with exact area conservation and homology audit.
        let (vertices, faces, final_boundary) = if let Some((m_verts, m_faces, m_bnd)) =
            merge_coplanar_planar_faces(&vertices, &faces, scale_ref)
        {
            (m_verts, m_faces, m_bnd)
        } else {
            (vertices, faces, boundary.clone())
        };

        let edges = extract_logical_edges(&vertices, &faces, scale_ref);
        let revision = compute_revision_hash(0, &faces, &edges);

        Self {
            revision,
            vertices,
            faces,
            edges,
            boundary: final_boundary,
            witnesses: Vec::new(),
        }
    }

    /// Contact witnesses valid on this revision.
    pub fn witnesses(&self) -> &[ContactWitness] {
        &self.witnesses
    }

    /// Returns this revision with `extra` witnesses recorded.
    pub fn with_witnesses(mut self, extra: Vec<ContactWitness>) -> Self {
        self.witnesses.extend(extra);
        self
    }

    /// Revision stamp of this immutable table.
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Underlying audited manifold boundary.
    pub fn boundary(&self) -> &LeafBoundary {
        &self.boundary
    }

    /// All vertices in this revision.
    pub fn vertices(&self) -> &[ResultVertex] {
        &self.vertices
    }

    /// All topological faces in this revision (1-to-1 with `boundary().faces()`).
    pub fn faces(&self) -> &[ResultFace] {
        &self.faces
    }

    /// All extracted edges (including artificial seams; use [`Self::logical_edges`]
    /// for selection).
    pub fn all_edges(&self) -> &[ResultEdge] {
        &self.edges
    }

    /// Active logical edges (artificial smooth seams and chord stations excluded).
    pub fn logical_edges(&self) -> impl Iterator<Item = &ResultEdge> {
        self.edges.iter().filter(|e| !e.is_artificial)
    }

    /// Logical face views (aggregating multi-patch smooth carriers under `group_id`).
    pub fn logical_faces(&self) -> Vec<LogicalFaceView> {
        let mut by_group: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            by_group.entry(f.group_id).or_default().push(fi);
        }
        let mut out = Vec::with_capacity(by_group.len());
        for (gid, patches) in by_group {
            let rep = &self.faces[patches[0]];
            let mut total_area = 0.0;
            let mut weighted_center = [0.0; 3];
            for &pi in &patches {
                let pf = &self.faces[pi];
                let w = pf.area.max(1.0e-12);
                total_area += pf.area;
                weighted_center = add(weighted_center, scale(pf.centroid, w));
            }
            let denom = patches
                .iter()
                .map(|&pi| self.faces[pi].area.max(1.0e-12))
                .sum::<f64>()
                .max(1.0e-12);
            let center = scale(weighted_center, 1.0 / denom);
            let (normal, axis, radius) = match &rep.carrier {
                FaceCarrier::Plane { normal, .. } => (Some(*normal), None, None),
                FaceCarrier::Cylinder { axis, radius, .. } => (None, Some(*axis), Some(*radius)),
                FaceCarrier::Cone { axis, .. } => (None, Some(*axis), None),
                FaceCarrier::Sphere { radius, .. } => (None, None, Some(*radius)),
                FaceCarrier::Torus {
                    axis, major_radius, ..
                } => (None, Some(*axis), Some(*major_radius)),
                FaceCarrier::Rational { .. } | FaceCarrier::Faceted => (None, None, None),
            };
            let mut edge_ids: Vec<EdgeId> = Vec::new();
            for edge in self.logical_edges() {
                if edge.face_group_left == gid || edge.face_group_right == gid {
                    edge_ids.push(edge.id);
                }
            }
            out.push(LogicalFaceView {
                id: gid,
                geom_type: rep.carrier.geom_type_name(),
                center,
                normal,
                axis,
                radius,
                area: total_area,
                patch_indices: patches,
                edge_ids,
            });
        }
        out
    }

    /// Resolves one replayable [`EdgeHandle`] unambiguously against this revision.
    /// Never falls back to proximity or positional indices.
    pub fn resolve_edge(&self, handle: EdgeHandle) -> Result<usize, Cause> {
        let mut by_id: Vec<usize> = self
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.is_artificial && e.id == handle.id)
            .map(|(i, _)| i)
            .collect();
        if by_id.len() == 1 {
            return Ok(by_id.remove(0));
        }
        let pair_matches: Vec<usize> = self
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !e.is_artificial
                    && e.handle.face_a == handle.face_a
                    && e.handle.face_b == handle.face_b
                    && e.handle.restriction == handle.restriction
            })
            .map(|(i, _)| i)
            .collect();
        match pair_matches.as_slice() {
            [idx] => Ok(*idx),
            [] => Err(table_refusal(
                "edge handle did not resolve to any active edge in this revision",
            )),
            _ => Err(table_refusal(
                "edge handle resolved ambiguously to multiple edges",
            )),
        }
    }

    /// Resolves an edge by its stable [`EdgeId`].
    pub fn edge_by_id(&self, id: EdgeId) -> Option<(usize, &ResultEdge)> {
        self.edges
            .iter()
            .enumerate()
            .find(|(_, e)| !e.is_artificial && e.id == id)
    }

    /// Atomic transactional boundary replacement (Step 3 §4, §7).
    ///
    /// Replaces the specified `removed_faces` with `new_faces` over `new_vertices`,
    /// preserving all unaffected faces and their stable `FaceId`s verbatim.
    /// Validates closed manifoldness (`LeafBoundary::from_face_inputs`),
    /// mod-2 homology + Euler gate (`homology_passes`), and finite geometry
    /// before publishing a new revision. On any validation failure, returns a
    /// typed [`Cause`] and leaves `self` untouched.
    pub fn replace_faces(
        &self,
        new_vertices: Vec<[f64; 3]>,
        removed_faces: &BTreeSet<usize>,
        new_faces: Vec<FacePatchSpec>,
    ) -> Result<Self, Cause> {
        if new_vertices
            .iter()
            .flat_map(|p| p.iter())
            .any(|c| !c.is_finite())
        {
            return Err(table_refusal(
                "replacement vertex has non-finite coordinate",
            ));
        }

        let (new_faces, weld_parent, edge_splits) =
            collapse_vanishing_faces(&new_vertices, new_faces);

        let mut assembled_specs: Vec<FacePatchSpec> = Vec::with_capacity(
            self.faces.len().saturating_sub(removed_faces.len()) + new_faces.len(),
        );

        // Keep all unaffected faces in original order with their exact FaceIds.
        // If vanishing-face collapse welded any vertices or split edges, apply
        // the exact same weld + split + spike cleanup to surviving faces so
        // shared edge vertex indices stay consistent across the entire boundary.
        for (fi, face) in self.faces.iter().enumerate() {
            if removed_faces.contains(&fi) {
                continue;
            }
            let spec = FacePatchSpec {
                id: face.id,
                group_id: face.group_id,
                carrier: face.carrier.clone(),
                outer: face.outer.clone(),
                holes: face.holes.clone(),
                provenance: face.provenance,
            };
            if weld_parent.is_empty() && edge_splits.is_empty() {
                assembled_specs.push(spec);
            } else if let Some(welded) = apply_vertex_weld(spec, &weld_parent, &edge_splits) {
                assembled_specs.push(welded);
            }
        }
        assembled_specs.extend(new_faces);

        if assembled_specs.is_empty() {
            return Err(table_refusal("replacement left zero boundary faces"));
        }

        // Compact unused vertices while keeping exact coordinates.
        let mut remap: Vec<usize> = vec![usize::MAX; new_vertices.len()];
        let mut compact_pts: Vec<[f64; 3]> = Vec::with_capacity(new_vertices.len());
        let mut compact_vids: Vec<VertexId> = Vec::with_capacity(new_vertices.len());
        for spec in &mut assembled_specs {
            for v in spec.outer.iter_mut() {
                *v = compact_vertex(
                    *v,
                    &new_vertices,
                    &self.vertices,
                    self.revision,
                    &mut remap,
                    &mut compact_pts,
                    &mut compact_vids,
                )?;
            }
            for hole in &mut spec.holes {
                for v in hole.iter_mut() {
                    *v = compact_vertex(
                        *v,
                        &new_vertices,
                        &self.vertices,
                        self.revision,
                        &mut remap,
                        &mut compact_pts,
                        &mut compact_vids,
                    )?;
                }
            }
        }

        // Build LeafFaceInputs carrying exact RationalNets and PlanarFrames.
        let mut face_inputs: Vec<LeafFaceInput> = Vec::with_capacity(assembled_specs.len());
        for spec in &assembled_specs {
            let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
                face_input_carriers_and_net(&compact_pts, &spec.outer, &spec.holes, &spec.carrier);
            face_inputs.push(LeafFaceInput {
                loop_: spec.outer.clone(),
                carriers,
                holes: spec.holes.clone(),
                hole_carriers,
                net,
                outer_uv,
                hole_uvs,
                carrier_id: None,
                span_uv_domain,
            });
        }

        // Independent topological audit: closed, oriented, manifold.
        let boundary = LeafBoundary::from_face_inputs(compact_pts.clone(), face_inputs)
            .ok_or_else(|| {
                table_refusal(
                    "replacement boundary failed closed manifold/orientation incidence audit",
                )
            })?;

        if !homology_passes(&boundary) {
            return Err(table_refusal(
                "replacement boundary failed mod-2 homology / Euler gate",
            ));
        }

        let scale_ref = table_scale_ref(boundary.vertices());

        let vertices: Vec<ResultVertex> = compact_pts
            .iter()
            .zip(compact_vids)
            .map(|(&point, id)| ResultVertex { id, point })
            .collect();

        // Recompute face areas/centroids and logical edges; keep unaffected FaceIds.
        let face_carriers: Vec<FaceCarrier> =
            assembled_specs.iter().map(|s| s.carrier.clone()).collect();
        let face_ids: Vec<FaceId> = assembled_specs.iter().map(|s| s.id).collect();
        let group_ids: Vec<FaceId> = assembled_specs.iter().map(|s| s.group_id).collect();
        // Ensure any newly authored smooth patches with matching carriers share a group_id.
        let source_leaves: Vec<Option<usize>> = assembled_specs
            .iter()
            .map(|s| s.provenance.map(|p| p.source_leaf()))
            .collect();
        let merged_groups = assign_smooth_face_groups(
            boundary.faces(),
            boundary.vertices(),
            &face_carriers,
            &group_ids,
            &source_leaves,
            scale_ref,
        );

        let faces: Vec<ResultFace> = assembled_specs
            .into_iter()
            .enumerate()
            .map(|(fi, spec)| {
                let (area, centroid) =
                    face_area_and_centroid(&compact_pts, &spec.outer, &spec.holes, &spec.carrier);
                ResultFace {
                    id: face_ids[fi],
                    group_id: merged_groups[fi],
                    carrier: spec.carrier,
                    outer: spec.outer,
                    holes: spec.holes,
                    provenance: spec.provenance,
                    area,
                    centroid,
                }
            })
            .collect();

        let edges = extract_logical_edges(&vertices, &faces, scale_ref);
        let revision = compute_revision_hash(self.revision.wrapping_add(1), &faces, &edges);

        // A replaced face invalidates every witness that speaks for its
        // logical group; witnesses on untouched faces carry over.
        let removed_groups: BTreeSet<FaceId> = removed_faces
            .iter()
            .filter_map(|&fi| self.faces.get(fi))
            .flat_map(|f| [f.id, f.group_id])
            .collect();
        let witnesses = self
            .witnesses
            .iter()
            .filter(|w| {
                !removed_groups.contains(&w.faces.0) && !removed_groups.contains(&w.faces.1)
            })
            .cloned()
            .collect();

        Ok(Self {
            revision,
            vertices,
            faces,
            edges,
            boundary,
            witnesses,
        })
    }

    /// Converts this [`ResultTable`] into a leaf-grade [`LeafSolid`] with exact
    /// rational nets and planar frames so a rewritten solid can re-enter a
    /// subsequent Boolean operation as an operand (Step 3 P0e).
    pub fn to_leaf_solid(&self) -> Option<LeafSolid> {
        let mut pts: Vec<[f64; 3]> = self.vertices.iter().map(|v| v.point).collect();
        let mut twin_face: HashMap<(usize, usize), usize> = HashMap::new();
        for (fi, face) in self.faces.iter().enumerate() {
            let n = face.outer.len();
            for k in 0..n {
                twin_face.insert((face.outer[k], face.outer[(k + 1) % n]), fi);
            }
            for h in &face.holes {
                let m = h.len();
                for k in 0..m {
                    twin_face.insert((h[k], h[(k + 1) % m]), fi);
                }
            }
        }
        let mut seg_circle_edge: HashMap<(usize, usize), usize> = HashMap::new();
        for (ei, edge) in self.edges.iter().enumerate() {
            if matches!(edge.carrier, EdgeCarrier::Circle { .. }) {
                for w in edge.chain.windows(2) {
                    seg_circle_edge.insert((w[0], w[1]), ei);
                    seg_circle_edge.insert((w[1], w[0]), ei);
                }
            }
        }
        let mut face_inputs: Vec<LeafFaceInput> = Vec::with_capacity(self.faces.len());
        for (fi, face) in self.faces.iter().enumerate() {
            // R3 `float_cover` expects simply-connected planar faces (`holes: []`).
            // Split any holed planar face via exact existing-vertex triangulation so
            // all outer/hole half-edges and internal diagonals stay closed manifold.
            if !face.holes.is_empty() && matches!(face.carrier, FaceCarrier::Plane { .. }) {
                if emit_holed_planar_circular_collars(
                    &mut pts,
                    &face.outer,
                    &face.holes,
                    &face.carrier,
                    &self.edges,
                    &seg_circle_edge,
                    &twin_face,
                    &mut face_inputs,
                ) {
                    continue;
                }
                if let Some(lf) = self.boundary.faces().get(fi) {
                    let tris = super::nassemble::triangulate_leaf_face(&pts, lf);
                    if !tris.is_empty() {
                        for [a, b, c] in tris {
                            let tri_loop = vec![a, b, c];
                            let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
                                face_input_carriers_and_net(&pts, &tri_loop, &[], &face.carrier);
                            face_inputs.push(LeafFaceInput {
                                loop_: tri_loop,
                                carriers,
                                holes: Vec::new(),
                                hole_carriers,
                                net,
                                outer_uv,
                                hole_uvs,
                                carrier_id: None,
                                span_uv_domain,
                            });
                        }
                        continue;
                    }
                }
            }
            if face.holes.is_empty() && matches!(face.carrier, FaceCarrier::Plane { .. }) {
                if emit_planar_disk_ogrid(
                    &mut pts,
                    &face.outer,
                    &face.carrier,
                    &self.edges,
                    &seg_circle_edge,
                    &twin_face,
                    &mut face_inputs,
                ) {
                    continue;
                }
                if emit_planar_open_arc_wings(
                    &mut pts,
                    &face.outer,
                    &face.carrier,
                    &self.edges,
                    &seg_circle_edge,
                    &twin_face,
                    &mut face_inputs,
                ) {
                    continue;
                }
            }
            let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
                face_input_carriers_and_net(&pts, &face.outer, &face.holes, &face.carrier);
            face_inputs.push(LeafFaceInput {
                loop_: face.outer.clone(),
                carriers,
                holes: face.holes.clone(),
                hole_carriers,
                net,
                outer_uv,
                hole_uvs,
                carrier_id: None,
                span_uv_domain,
            });
        }
        let boundary = LeafBoundary::from_face_inputs(pts, face_inputs)?;
        Some(LeafSolid::from_boundary(self.revision, boundary))
    }

    /// Topological invariants of the realized boundary complex and its manifold
    /// normalization: edge-connected `shells`, topological `components`, both
    /// global `euler_characteristic` and `normalized_euler_characteristic`,
    /// `open_edges`, `nonmanifold_edges`, `pinch_vertices`, and
    /// `irregular_vertex_links`.
    pub fn topology_summary(&self) -> TopologySummary {
        let face_count = self.faces.len();
        if face_count == 0 {
            return TopologySummary::default();
        }
        let face_loops: Vec<Vec<&[usize]>> = self
            .faces
            .iter()
            .map(|face| {
                std::iter::once(face.outer.as_slice())
                    .chain(face.holes.iter().map(Vec::as_slice))
                    .collect()
            })
            .collect();
        let unpinched = unpinch_vertex_umbrellas(&face_loops);
        let mut used_vertices: BTreeSet<usize> = BTreeSet::new();
        let mut raw_edge_uses: BTreeMap<(usize, usize), (usize, usize, Vec<usize>)> =
            BTreeMap::new();
        let mut norm_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut vert_faces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut face_euler: i64 = 0;
        for (fi, face) in self.faces.iter().enumerate() {
            face_euler += 1 - face.holes.len() as i64;
            for (li, lp) in face_loops[fi].iter().enumerate() {
                let n = lp.len();
                if n < 2 {
                    continue;
                }
                let u_lp = &unpinched.corner_vertex[fi][li];
                for k in 0..n {
                    let a_raw = lp[k];
                    let b_raw = lp[(k + 1) % n];
                    if a_raw == b_raw {
                        continue;
                    }
                    used_vertices.insert(a_raw);
                    used_vertices.insert(b_raw);
                    let vf = vert_faces.entry(a_raw).or_default();
                    if vf.last().copied() != Some(fi) {
                        vf.push(fi);
                    }
                    let key_raw = (a_raw.min(b_raw), a_raw.max(b_raw));
                    let entry = raw_edge_uses
                        .entry(key_raw)
                        .or_insert_with(|| (0, 0, Vec::new()));
                    if a_raw < b_raw {
                        entry.0 += 1;
                    } else {
                        entry.1 += 1;
                    }
                    if entry.2.last().copied() != Some(fi) {
                        entry.2.push(fi);
                    }
                    let a_u = u_lp[k];
                    let b_u = u_lp[(k + 1) % n];
                    norm_edges.insert((a_u.min(b_u), a_u.max(b_u)));
                }
            }
        }
        let mut shell_parent: Vec<usize> = (0..face_count).collect();
        let mut comp_parent: Vec<usize> = (0..face_count).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        let union = |parent: &mut [usize], a: usize, b: usize| {
            let ra = find(parent, a);
            let rb = find(parent, b);
            if ra != rb {
                parent[rb] = ra;
            }
        };
        let mut open_edges = 0usize;
        let mut nonmanifold_edges = 0usize;
        for (fwd, rev, faces) in raw_edge_uses.values() {
            let total = fwd + rev;
            if total == 1 {
                open_edges += 1;
            } else if total > 2 || (total == 2 && !(*fwd == 1 && *rev == 1)) {
                nonmanifold_edges += 1;
            }
            if let Some(&first) = faces.first() {
                for &other in faces.iter().skip(1) {
                    union(&mut shell_parent, first, other);
                    union(&mut comp_parent, first, other);
                }
            }
        }
        for faces in vert_faces.values() {
            if let Some(&first) = faces.first() {
                for &other in faces.iter().skip(1) {
                    union(&mut comp_parent, first, other);
                }
            }
        }
        let mut shell_roots: BTreeSet<usize> = BTreeSet::new();
        let mut comp_roots: BTreeSet<usize> = BTreeSet::new();
        for i in 0..face_count {
            shell_roots.insert(find(&mut shell_parent, i));
            comp_roots.insert(find(&mut comp_parent, i));
        }
        let euler_characteristic =
            used_vertices.len() as i64 - raw_edge_uses.len() as i64 + face_euler;
        let normalized_euler_characteristic =
            unpinched.active_unpinched_vertices as i64 - norm_edges.len() as i64 + face_euler;
        TopologySummary {
            shells: shell_roots.len(),
            components: comp_roots.len(),
            euler_characteristic,
            normalized_euler_characteristic,
            open_edges,
            nonmanifold_edges,
            pinch_vertices: unpinched.pinch_vertices,
            irregular_vertex_links: unpinched.irregular_vertex_links,
        }
    }

    /// Exact bounding box `[min, max]` of the realized solid (including curved
    /// rational control net hulls when present).
    pub fn bbox(&self) -> [[f64; 3]; 2] {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in &self.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v.point[k]);
                hi[k] = hi[k].max(v.point[k]);
            }
        }
        for face in &self.faces {
            if let Some(net) = face.carrier.rational_net() {
                // Sample rational surface interior restricted to its active trimmed
                // `loop_uv` domain so untrimmed cutter extensions never bloat bbox.
                let mut u_lo = f64::INFINITY;
                let mut u_hi = f64::NEG_INFINITY;
                let mut v_lo = f64::INFINITY;
                let mut v_hi = f64::NEG_INFINITY;
                for &[u, v] in net.loop_uv() {
                    u_lo = u_lo.min(u);
                    u_hi = u_hi.max(u);
                    v_lo = v_lo.min(v);
                    v_hi = v_hi.max(v);
                }
                if let Some((_, depart)) = net.pole() {
                    u_lo = u_lo.min(depart[0]);
                    u_hi = u_hi.max(depart[0]);
                    v_lo = v_lo.min(depart[1]);
                    v_hi = v_hi.max(depart[1]);
                }
                if !(u_lo.is_finite() && v_lo.is_finite()) {
                    continue;
                }
                for iu in 0..=4 {
                    let u = u_lo + (u_hi - u_lo) * (iu as f64 / 4.0);
                    for iv in 0..=4 {
                        let v = v_lo + (v_hi - v_lo) * (iv as f64 / 4.0);
                        if let Some(p) = net.eval_uv([u, v]) {
                            for k in 0..3 {
                                lo[k] = lo[k].min(p[k]);
                                hi[k] = hi[k].max(p[k]);
                            }
                        }
                    }
                }
            }
        }
        if !lo[0].is_finite() {
            return [[0.0; 3], [0.0; 3]];
        }
        [lo, hi]
    }

    /// Exact carrier-aware volume and surface area computed from the table's
    /// exact face carriers (exact planar divergence + adaptive (G7, K15) surface
    /// and curved-SSI boundary quadrature + boundary strip closure).
    pub fn exact_volume_and_area(&self) -> (f64, f64) {
        let pts: Vec<[f64; 3]> = self.vertices.iter().map(|v| v.point).collect();
        // Shift flux integration to the solid's vertex centroid so thin slabs
        // far from the world origin do not suffer O(R^3) cancellation. By
        // Gauss's theorem on a closed boundary, div(x - c) = 3 identically.
        let ref_pt = vertices_centroid(&pts);
        let scale_ref = table_scale_ref(&pts);

        enum FaceMeasurePlan<'a> {
            Chart {
                chart: AnalyticChart,
                loops: Vec<ChartLoop>,
            },
            Net {
                net: &'a RationalNet,
                hole_uvs: Vec<Vec<[f64; 2]>>,
            },
            Plane {
                origin: [f64; 3],
                normal: [f64; 3],
            },
            Faceted,
        }

        let mut face_plans: Vec<FaceMeasurePlan<'_>> = Vec::with_capacity(self.faces.len());
        let mut half_edge_face: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut dup_half_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut face_edge_q: BTreeMap<(usize, usize, usize), ([f64; 2], [f64; 2])> =
            BTreeMap::new();

        for (fi, face) in self.faces.iter().enumerate() {
            for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
                let m = lp.len();
                for k in 0..m {
                    let a = lp[k];
                    let b = lp[(k + 1) % m];
                    if a != b && half_edge_face.insert((a, b), fi).is_some() {
                        dup_half_edges.insert((a, b));
                    }
                }
            }

            let plan = if let Some((chart, loops)) = AnalyticChart::of(&face.carrier)
                .and_then(|base| base.of_face(&pts, face))
                .and_then(|chart| chart.loops_unwrapped(&pts, face).map(|l| (chart, l)))
            {
                for (lp, cl) in std::iter::once(&face.outer)
                    .chain(face.holes.iter())
                    .zip(&loops)
                {
                    let sc = cl.coords.len();
                    for s in 0..sc {
                        if let Some(edge_pos) = cl.seg_to_edge[s] {
                            let a = lp[edge_pos];
                            let b = lp[(edge_pos + 1) % lp.len()];
                            let qa = cl.coords[s];
                            let qb = cl.seg_end(s);
                            face_edge_q.insert((fi, a, b), (qa, qb));
                        }
                    }
                }
                FaceMeasurePlan::Chart { chart, loops }
            } else if let Some(net) = face.carrier.rational_net() {
                if let Some(hole_uvs) = (net.loop_uv().len() == face.outer.len())
                    .then(|| hole_loops_on_net(&pts, &face.holes, net))
                    .flatten()
                {
                    let n = face.outer.len();
                    let uvs = net.loop_uv();
                    let pole = net.pole();
                    for k in 0..n {
                        let a = face.outer[k];
                        let b = face.outer[(k + 1) % n];
                        let ua = match pole {
                            Some((at, depart)) if at == k => depart,
                            _ => uvs[k],
                        };
                        let ub = uvs[(k + 1) % n];
                        face_edge_q.insert((fi, a, b), (ua, ub));
                    }
                    for (hole, h_uvs) in face.holes.iter().zip(&hole_uvs) {
                        let m = hole.len();
                        for k in 0..m {
                            face_edge_q.insert(
                                (fi, hole[k], hole[(k + 1) % m]),
                                (h_uvs[k], h_uvs[(k + 1) % m]),
                            );
                        }
                    }
                    FaceMeasurePlan::Net { net, hole_uvs }
                } else if let FaceCarrier::Plane { origin, normal, .. } = &face.carrier {
                    if let Some(n_c) = normalize(*normal) {
                        FaceMeasurePlan::Plane {
                            origin: *origin,
                            normal: n_c,
                        }
                    } else {
                        FaceMeasurePlan::Faceted
                    }
                } else {
                    FaceMeasurePlan::Faceted
                }
            } else if let FaceCarrier::Plane { origin, normal, .. } = &face.carrier {
                if let Some(n_c) = normalize(*normal) {
                    FaceMeasurePlan::Plane {
                        origin: *origin,
                        normal: n_c,
                    }
                } else {
                    FaceMeasurePlan::Faceted
                }
            } else {
                FaceMeasurePlan::Faceted
            };
            face_plans.push(plan);
        }

        let surf_eval_of = |fi: usize| -> Option<SurfaceEval<'_>> {
            match &face_plans[fi] {
                FaceMeasurePlan::Chart { chart, .. } => Some(SurfaceEval::Chart(*chart)),
                FaceMeasurePlan::Net { net, .. } => Some(SurfaceEval::Net(net)),
                FaceMeasurePlan::Plane { .. } | FaceMeasurePlan::Faceted => None,
            }
        };

        let find_net_seam = |fi: usize,
                             fj: usize,
                             a: usize,
                             b: usize,
                             pa: [f64; 3],
                             pb: [f64; 3]|
         -> Option<(&RationalNet, [f64; 2], [f64; 2])> {
            for (face_idx, va, vb, p_start, p_end) in [(fi, a, b, pa, pb), (fj, b, a, pb, pa)] {
                let net = self.faces[face_idx].carrier.rational_net()?;
                if net.loop_uv().len() != self.faces[face_idx].outer.len() {
                    continue;
                }
                let lp = &self.faces[face_idx].outer;
                let uvs = net.loop_uv();
                let n = lp.len();
                for k in 0..n {
                    if lp[k] == va && lp[(k + 1) % n] == vb {
                        let ua = match net.pole() {
                            Some((at, depart)) if at == k => depart,
                            _ => uvs[k],
                        };
                        let ub = uvs[(k + 1) % n];
                        let is_param_line = (ua[0] - ub[0]).abs() <= 1.0e-9 // H-3: dimensionless UV seam check
                            || (ua[1] - ub[1]).abs() <= 1.0e-9; // H-3: dimensionless UV seam check
                        if !is_param_line {
                            continue;
                        }
                        if let (Some(ea), Some(eb)) = (net.eval_uv(ua), net.eval_uv(ub)) {
                            let edge_tol = CARRIER_FIT_RATIO * scale_ref.max(MIN_EXTENT)
                                + ArithmeticBound::of_coords(&[p_start, p_end]).as_f64();
                            if norm(sub(ea, p_start)) <= edge_tol
                                && norm(sub(eb, p_end)) <= edge_tol
                            {
                                return Some(if face_idx == fi {
                                    (net, ua, ub)
                                } else {
                                    (net, ub, ua)
                                });
                            }
                        }
                    }
                }
            }
            None
        };

        let build_curved_strip = |fi: usize,
                                  a: usize,
                                  b: usize,
                                  qa: [f64; 2],
                                  qb: [f64; 2]|
         -> EdgeStrip<'_> {
            let fallback = || match &face_plans[fi] {
                FaceMeasurePlan::Chart { chart, .. } => EdgeStrip::Chart {
                    chart: *chart,
                    a: qa,
                    b: qb,
                },
                FaceMeasurePlan::Net { net, .. } => EdgeStrip::NetEdge {
                    net,
                    ua: qa,
                    ub: qb,
                },
                FaceMeasurePlan::Plane { .. } | FaceMeasurePlan::Faceted => EdgeStrip::Segment {
                    a: pts.get(a).copied().unwrap_or([0.0; 3]),
                    b: pts.get(b).copied().unwrap_or([0.0; 3]),
                    planar_normal: None,
                },
            };
            if a == b || dup_half_edges.contains(&(a, b)) || dup_half_edges.contains(&(b, a)) {
                return fallback();
            }
            let Some(&fj) = half_edge_face.get(&(b, a)) else {
                return fallback();
            };
            let (Some(&pa), Some(&pb)) = (pts.get(a), pts.get(b)) else {
                return fallback();
            };
            let Some(surf_i) = surf_eval_of(fi) else {
                return fallback();
            };
            if fi == fj
                || self.faces[fi]
                    .carrier
                    .same_smooth_surface(&self.faces[fj].carrier, scale_ref)
            {
                if let FaceMeasurePlan::Chart { chart, .. } = &face_plans[fi] {
                    let seam_net = find_net_seam(fi, fj, a, b, pa, pb);
                    if seam_net.is_some() || matches!(chart.kind, ChartKind::Sphere { .. }) {
                        return EdgeStrip::SameSurfaceChartCurve {
                            chart: *chart,
                            qa,
                            qb,
                            pa,
                            pb,
                            seam_net,
                        };
                    }
                }
                return fallback();
            }
            match &face_plans[fj] {
                FaceMeasurePlan::Plane { origin, normal, .. } => {
                    if let FaceMeasurePlan::Chart { chart, .. } = &face_plans[fi] {
                        let ruling_tol = 1.0e-7; // H-3: dimensionless ruling / cap tolerance
                        let is_ruling = (qa[0] - qb[0]).abs() <= ruling_tol;
                        let is_axis_cap = (qa[1] - qb[1]).abs() <= ruling_tol * scale_ref
                            && dot(chart.axis, *normal).abs() >= 1.0 - ruling_tol;
                        if matches!(
                            chart.kind,
                            ChartKind::Cylinder { .. } | ChartKind::Cone { .. }
                        ) && (is_ruling || is_axis_cap)
                        {
                            return EdgeStrip::Chart {
                                chart: *chart,
                                a: qa,
                                b: qb,
                            };
                        }
                    }
                    EdgeStrip::SurfacePlaneCurve {
                        surf: surf_i,
                        qa,
                        qb,
                        pa,
                        pb,
                        plane_origin: *origin,
                        plane_normal: *normal,
                        scale_ref,
                    }
                }
                FaceMeasurePlan::Chart { .. } | FaceMeasurePlan::Net { .. } => {
                    if let Some((seam_net, ua, ub)) = find_net_seam(fi, fj, a, b, pa, pb) {
                        match &face_plans[fi] {
                            FaceMeasurePlan::Chart { chart, .. } => {
                                return EdgeStrip::SameSurfaceChartCurve {
                                    chart: *chart,
                                    qa,
                                    qb,
                                    pa,
                                    pb,
                                    seam_net: Some((seam_net, ua, ub)),
                                };
                            }
                            FaceMeasurePlan::Net { net, .. } if std::ptr::eq(seam_net, *net) => {
                                return EdgeStrip::NetEdge {
                                    net: seam_net,
                                    ua,
                                    ub,
                                };
                            }
                            _ => {}
                        }
                    }
                    let Some(surf_j) = surf_eval_of(fj) else {
                        return fallback();
                    };
                    let Some(&(qj_b, qj_a)) = face_edge_q.get(&(fj, b, a)) else {
                        return fallback();
                    };
                    if fi < fj {
                        build_checked_pair_strip(
                            surf_i, qa, qb, surf_j, qj_a, qj_b, pa, pb, scale_ref, true,
                        )
                    } else {
                        build_checked_pair_strip(
                            surf_j, qj_b, qj_a, surf_i, qb, qa, pb, pa, scale_ref, false,
                        )
                    }
                    .unwrap_or_else(fallback)
                }
                FaceMeasurePlan::Faceted => fallback(),
            }
        };

        let max_c_all = max_abs_coord(&pts);
        let mut total_flux = 0.0;
        let mut total_area = 0.0;
        let mut planar_face_signed_area: BTreeMap<usize, f64> = BTreeMap::new();
        let mut edge_images: BTreeMap<(usize, usize), Vec<(usize, usize, usize, EdgeStrip<'_>)>> =
            BTreeMap::new();

        for (fi, face) in self.faces.iter().enumerate() {
            match &face_plans[fi] {
                FaceMeasurePlan::Chart { chart, loops } => {
                    let mut loop_strips: Vec<Vec<Option<EdgeStrip<'_>>>> =
                        Vec::with_capacity(loops.len());
                    for (lp, cl) in std::iter::once(&face.outer)
                        .chain(face.holes.iter())
                        .zip(loops)
                    {
                        let sc = cl.coords.len();
                        let mut seg_strips = Vec::with_capacity(sc);
                        for s in 0..sc {
                            if let Some(edge_pos) = cl.seg_to_edge[s] {
                                let a = lp[edge_pos];
                                let b = lp[(edge_pos + 1) % lp.len()];
                                let qa = cl.coords[s];
                                let qb = cl.seg_end(s);
                                seg_strips.push(Some(build_curved_strip(fi, a, b, qa, qb)));
                            } else {
                                seg_strips.push(None);
                            }
                        }
                        loop_strips.push(seg_strips);
                    }
                    let measured = chart.measure_with_strips(
                        &pts,
                        face,
                        loops,
                        &loop_strips,
                        ref_pt,
                        scale_ref,
                    );
                    total_flux += measured.flux;
                    total_area += measured.area;
                    for (lp, (cl, seg_strips)) in std::iter::once(&face.outer)
                        .chain(face.holes.iter())
                        .zip(loops.iter().zip(loop_strips))
                    {
                        for (s, strip_opt) in seg_strips.into_iter().enumerate() {
                            if let (Some(edge_pos), Some(strip)) = (cl.seg_to_edge[s], strip_opt) {
                                let a = lp[edge_pos];
                                let b = lp[(edge_pos + 1) % lp.len()];
                                edge_images
                                    .entry((a.min(b), a.max(b)))
                                    .or_default()
                                    .push((fi, a, b, strip));
                            }
                        }
                    }
                }
                FaceMeasurePlan::Net { net, hole_uvs } => {
                    let n = face.outer.len();
                    let uvs = net.loop_uv();
                    let pole = net.pole();
                    let mut outer_strips: Vec<(bool, Option<(usize, usize)>, EdgeStrip<'_>)> =
                        Vec::with_capacity(n + 1);
                    for k in 0..n {
                        let a = face.outer[k];
                        let b = face.outer[(k + 1) % n];
                        let ua = match pole {
                            Some((at, depart)) if at == k => depart,
                            _ => uvs[k],
                        };
                        let ub = uvs[(k + 1) % n];
                        if let Some((at, depart)) = pole {
                            if at == k {
                                outer_strips.push((
                                    false,
                                    None,
                                    EdgeStrip::NetEdge {
                                        net,
                                        ua: uvs[at],
                                        ub: depart,
                                    },
                                ));
                            }
                        }
                        let strip = build_curved_strip(fi, a, b, ua, ub);
                        outer_strips.push((true, Some((a, b)), strip));
                    }

                    let use_tri_debug =
                        super::diag::on("LOOK_NET_FLUX_TRIANGLES") && hole_uvs.is_empty();
                    if use_tri_debug {
                        let (f_tri, a_tri) = integrate_rational_net_face(net, ref_pt);
                        total_flux += f_tri;
                        total_area += a_tri;
                    } else {
                        let outer_edge_refs: Vec<&EdgeStrip<'_>> =
                            outer_strips.iter().map(|(_, _, s)| s).collect();
                        let (outer_flux, outer_signed_area) =
                            integrate_net_boundary_strips(net, &outer_edge_refs, ref_pt);
                        let outer_sign = if outer_signed_area < 0.0 { -1.0 } else { 1.0 };
                        let mut net_flux = outer_flux;
                        let mut net_signed_area = outer_signed_area;

                        for (hole, h_uvs) in face.holes.iter().zip(hole_uvs) {
                            let m = hole.len();
                            let mut h_strips: Vec<EdgeStrip<'_>> = Vec::with_capacity(m);
                            for k in 0..m {
                                let a = hole[k];
                                let b = hole[(k + 1) % m];
                                h_strips.push(build_curved_strip(
                                    fi,
                                    a,
                                    b,
                                    h_uvs[k],
                                    h_uvs[(k + 1) % m],
                                ));
                            }
                            let h_refs: Vec<&EdgeStrip<'_>> = h_strips.iter().collect();
                            let (hf, ha) = integrate_net_boundary_strips(net, &h_refs, ref_pt);
                            net_flux += hf;
                            net_signed_area += ha;
                            for (k, strip) in h_strips.into_iter().enumerate() {
                                let a = hole[k];
                                let b = hole[(k + 1) % m];
                                edge_images
                                    .entry((a.min(b), a.max(b)))
                                    .or_default()
                                    .push((fi, a, b, strip));
                            }
                        }
                        let a_tot = (outer_sign * net_signed_area).abs();
                        total_flux += net_flux;
                        total_area += a_tot;
                    }

                    for (emit, endpoints, strip) in outer_strips {
                        if emit {
                            if let Some((a, b)) = endpoints {
                                edge_images
                                    .entry((a.min(b), a.max(b)))
                                    .or_default()
                                    .push((fi, a, b, strip));
                            }
                        }
                    }
                }
                FaceMeasurePlan::Plane { normal, .. } => {
                    let n_carrier = *normal;
                    let mut signed_poly_area = 0.5 * dot(loop_newell(&pts, &face.outer), n_carrier);
                    for h in &face.holes {
                        signed_poly_area += 0.5 * dot(loop_newell(&pts, h), n_carrier);
                    }
                    planar_face_signed_area.insert(fi, signed_poly_area);
                    for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
                        let Some(&p0) = lp.first().and_then(|&i| pts.get(i)) else {
                            continue;
                        };
                        let n = lp.len();
                        for k in 0..n {
                            let from = lp[k];
                            let to = lp[(k + 1) % n];
                            let (Some(&a), Some(&b)) = (pts.get(from), pts.get(to)) else {
                                continue;
                            };
                            edge_images
                                .entry((from.min(to), from.max(to)))
                                .or_default()
                                .push((
                                    fi,
                                    from,
                                    to,
                                    EdgeStrip::Segment {
                                        a,
                                        b,
                                        planar_normal: Some(n_carrier),
                                    },
                                ));
                            let tri_area2 = shortest_edge_cross(p0, a, b);
                            total_flux += dot(sub(p0, ref_pt), tri_area2) / 2.0;
                        }
                    }
                }
                FaceMeasurePlan::Faceted => {
                    total_area += face.area;
                    for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
                        let Some(&p0) = lp.first().and_then(|&i| pts.get(i)) else {
                            continue;
                        };
                        let n = lp.len();
                        for k in 0..n {
                            let from = lp[k];
                            let to = lp[(k + 1) % n];
                            let (Some(&a), Some(&b)) = (pts.get(from), pts.get(to)) else {
                                continue;
                            };
                            edge_images
                                .entry((from.min(to), from.max(to)))
                                .or_default()
                                .push((
                                    fi,
                                    from,
                                    to,
                                    EdgeStrip::Segment {
                                        a,
                                        b,
                                        planar_normal: None,
                                    },
                                ));
                            let tri_area2 = shortest_edge_cross(p0, a, b);
                            total_flux += dot(sub(p0, ref_pt), tri_area2) / 2.0;
                        }
                    }
                }
            }
        }

        // Close chord-vs-curve strips between opposing faces sharing an edge.
        // `edge_images` is a `BTreeMap` keyed by canonical `(min_v, max_v)` so
        // iteration and accumulation order stay deterministic (N2/N3).
        for uses in edge_images.values() {
            if uses.len() != 2 {
                continue;
            }
            let (fi0, a0, b0, ref img0) = uses[0];
            let (fi1, a1, b1, ref img1) = uses[1];
            if a0 != b1 || b0 != a1 {
                continue;
            }
            if matches!(img0, EdgeStrip::Segment { .. })
                && matches!(img1, EdgeStrip::Segment { .. })
            {
                continue;
            }
            let same_smooth = fi0 == fi1
                || self.faces[fi0]
                    .carrier
                    .same_smooth_surface(&self.faces[fi1].carrier, scale_ref);
            total_flux += strip_flux(img0, img1, same_smooth, ref_pt, scale_ref, max_c_all);
            match (img0, img1) {
                (
                    EdgeStrip::Segment {
                        a,
                        planar_normal: Some(n_plane),
                        ..
                    },
                    curved,
                ) if !matches!(curved, EdgeStrip::Segment { .. }) => {
                    let lune = planar_lune_area(*a, curved, *n_plane, scale_ref, max_c_all);
                    if let Some(pa) = planar_face_signed_area.get_mut(&fi0) {
                        *pa += lune;
                    } else {
                        total_area += lune;
                    }
                }
                (
                    curved,
                    EdgeStrip::Segment {
                        a,
                        planar_normal: Some(n_plane),
                        ..
                    },
                ) if !matches!(curved, EdgeStrip::Segment { .. }) => {
                    let lune = planar_lune_area(*a, curved, *n_plane, scale_ref, max_c_all);
                    if let Some(pa) = planar_face_signed_area.get_mut(&fi1) {
                        *pa += lune;
                    } else {
                        total_area += lune;
                    }
                }
                _ => {}
            }
        }
        for signed_area in planar_face_signed_area.values() {
            total_area += signed_area.abs();
        }

        (total_flux / 3.0, total_area)
    }
}

/// Cross the two shortest edges of triangle `(p0, a, b)` to avoid `O(L^2 / w)`
/// cancellation on high-aspect thin strips.
fn shortest_edge_cross(p0: [f64; 3], a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let e0 = sub(a, p0);
    let e1 = sub(b, a);
    let e2 = sub(p0, b);
    let l0 = dot(e0, e0);
    let l1 = dot(e1, e1);
    let l2 = dot(e2, e2);
    if l0 >= l1 && l0 >= l2 {
        cross(e1, e2)
    } else if l1 >= l0 && l1 >= l2 {
        cross(e2, e0)
    } else {
        cross(e0, e1)
    }
}

#[derive(Clone, Copy)]
enum SurfaceEval<'a> {
    Chart(AnalyticChart),
    Net(&'a RationalNet),
}

impl<'a> SurfaceEval<'a> {
    fn jet(&self, q: [f64; 2]) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
        match self {
            Self::Chart(c) => Some(c.jet(q)),
            Self::Net(n) => eval_net_jet_uv_fast(n, [q[0].clamp(0.0, 1.0), q[1].clamp(0.0, 1.0)]),
        }
    }

    fn clamp_param(&self, q: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Net(_) => [q[0].clamp(0.0, 1.0), q[1].clamp(0.0, 1.0)],
            Self::Chart(c) => match c.kind {
                ChartKind::Cone { .. } => [q[0], q[1].max(0.0)],
                ChartKind::Sphere { .. } => [
                    q[0],
                    q[1].clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2),
                ],
                ChartKind::Cylinder { .. } | ChartKind::Torus { .. } => q,
            },
        }
    }

    fn project_point_d(
        &self,
        p: [f64; 3],
        dp: [f64; 3],
        q_seed: [f64; 2],
    ) -> Option<([f64; 2], [f64; 2], [f64; 3])> {
        match self {
            Self::Chart(c) => {
                let (q, dq) = c.project_point_d(p, dp, q_seed)?;
                let (p_proj, _, _) = c.jet(q);
                Some((q, dq, p_proj))
            }
            Self::Net(net) => {
                let mut q = [q_seed[0].clamp(0.0, 1.0), q_seed[1].clamp(0.0, 1.0)];
                const NET_RANK_RATIO: f64 = 1.0e-22; // H-3: dimensionless Jacobian rank check
                for _ in 0..6 {
                    let (pn, su, sv) = eval_net_jet_uv_fast(net, q)?;
                    let r = sub(p, pn);
                    let g00 = dot(su, su);
                    let g01 = dot(su, sv);
                    let g11 = dot(sv, sv);
                    let det = g00 * g11 - g01 * g01;
                    if !(det > NET_RANK_RATIO * g00 * g11) {
                        break;
                    }
                    let rhs0 = dot(su, r);
                    let rhs1 = dot(sv, r);
                    let du = (g11 * rhs0 - g01 * rhs1) / det;
                    let dv = (g00 * rhs1 - g01 * rhs0) / det;
                    q = [(q[0] + du).clamp(0.0, 1.0), (q[1] + dv).clamp(0.0, 1.0)];
                    const NET_STEP2_TOL: f64 = 1.0e-28; // H-3: dimensionless parameter convergence step
                    if du * du + dv * dv <= NET_STEP2_TOL {
                        break;
                    }
                }
                let (pn, su, sv) = eval_net_jet_uv_fast(net, q)?;
                let g00 = dot(su, su);
                let g01 = dot(su, sv);
                let g11 = dot(sv, sv);
                let det = g00 * g11 - g01 * g01;
                if !(det > NET_RANK_RATIO * g00 * g11) {
                    return None;
                }
                let r0 = dot(su, dp);
                let r1 = dot(sv, dp);
                let dq = [(g11 * r0 - g01 * r1) / det, (g00 * r1 - g01 * r0) / det];
                Some((q, dq, pn))
            }
        }
    }
}

enum EdgeStrip<'a> {
    Segment {
        a: [f64; 3],
        b: [f64; 3],
        planar_normal: Option<[f64; 3]>,
    },
    NetEdge {
        net: &'a RationalNet,
        ua: [f64; 2],
        ub: [f64; 2],
    },
    /// The image of a segment straight in an analytic chart's `(theta, x)`.
    Chart {
        chart: AnalyticChart,
        a: [f64; 2],
        b: [f64; 2],
    },
    /// Exact surface-plane intersection curve `surf(q(t))` projected via 2x2 Newton.
    SurfacePlaneCurve {
        surf: SurfaceEval<'a>,
        qa: [f64; 2],
        qb: [f64; 2],
        pa: [f64; 3],
        pb: [f64; 3],
        plane_origin: [f64; 3],
        plane_normal: [f64; 3],
        scale_ref: f64,
    },
    /// Exact surface-surface intersection curve `surf0(q0(t)) = surf1(q1(t))` projected via 4x4 Newton.
    SurfacePairCurve {
        surf0: SurfaceEval<'a>,
        q0_a: [f64; 2],
        q0_b: [f64; 2],
        surf1: SurfaceEval<'a>,
        q1_a: [f64; 2],
        q1_b: [f64; 2],
        pa: [f64; 3],
        pb: [f64; 3],
        scale_ref: f64,
        use_first: bool,
    },
    /// Same-smooth-surface seam projected onto `chart` from an authored `RationalNet` edge or great circle.
    SameSurfaceChartCurve {
        chart: AnalyticChart,
        qa: [f64; 2],
        qb: [f64; 2],
        pa: [f64; 3],
        pb: [f64; 3],
        seam_net: Option<(&'a RationalNet, [f64; 2], [f64; 2])>,
    },
}

fn solve_4x4(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let mut pivot_row = col;
        let mut max_val = 0.0_f64;
        for (r, row) in a.iter().enumerate().skip(col) {
            let v = row[col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        let row_scale = a[pivot_row]
            .iter()
            .fold(0.0_f64, |m, v| m.max(v.abs()))
            .max(MIN_EXTENT);
        const PIVOT_RANK_RATIO: f64 = 1.0e-13; // H-3: dimensionless 4x4 pivot rank check
        if !(max_val > PIVOT_RANK_RATIO * row_scale) || !max_val.is_finite() {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let piv = a[col][col];
        for r in (col + 1)..4 {
            let factor = a[r][col] / piv;
            if factor == 0.0 {
                continue;
            }
            for c in col..4 {
                a[r][c] -= factor * a[col][c];
            }
            b[r] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; 4];
    for i in (0..4).rev() {
        let mut s = b[i];
        for j in (i + 1)..4 {
            s -= a[i][j] * x[j];
        }
        x[i] = s / a[i][i];
        if !x[i].is_finite() {
            return None;
        }
    }
    Some(x)
}

fn max_abs_coord(pts: &[[f64; 3]]) -> f64 {
    pts.iter()
        .flat_map(|p| p.iter())
        .filter(|c| c.is_finite())
        .fold(0.0_f64, |m, c| m.max(c.abs()))
}

fn solve_surface_plane_newton(
    surf: SurfaceEval<'_>,
    qa: [f64; 2],
    qb: [f64; 2],
    pa: [f64; 3],
    pb: [f64; 3],
    plane_origin: [f64; 3],
    plane_normal: [f64; 3],
    _scale_ref: f64,
    t: f64,
) -> ([f64; 2], [f64; 2], [f64; 3], [f64; 3]) {
    let q_lin = [qa[0] + t * (qb[0] - qa[0]), qa[1] + t * (qb[1] - qa[1])];
    let dq_lin = [qb[0] - qa[0], qb[1] - qa[1]];
    let chord = sub(pb, pa);
    let chord_len = norm(chord);
    let linear_fallback = || match surf.jet(q_lin) {
        Some((p, su, sv)) => (
            q_lin,
            dq_lin,
            p,
            add(scale(su, dq_lin[0]), scale(sv, dq_lin[1])),
        ),
        None => (q_lin, dq_lin, add(pa, scale(chord, t)), chord),
    };
    if t <= 0.0 || t >= 1.0 || !(chord_len > MIN_EXTENT) {
        return linear_fallback();
    }
    let max_c = max_abs_coord(&[pa, pb]);
    let coord_ulp = 16.0 * f64::EPSILON * max_c;
    let mid_tol = (1.0e-12 * chord_len).max(16.0 * coord_ulp); // H-3: dimensionless fast-path plane check
    let q_mid = [0.5 * (qa[0] + qb[0]), 0.5 * (qa[1] + qb[1])];
    if let Some((p_mid, _, _)) = surf.jet(q_mid) {
        if dot(sub(p_mid, plane_origin), plane_normal).abs() <= mid_tol {
            return linear_fallback();
        }
    }
    let d_hat = scale(chord, 1.0 / chord_len);
    let p_lin = add(pa, scale(chord, t));
    let tol = (1.0e-13 * chord_len).max(coord_ulp); // H-3: dimensionless Newton residual ratio
    const PLANE_ROW_SIN2: f64 = 1.0e-12; // H-3: dimensionless surface-plane tangency check
    let mut q = q_lin;
    for _ in 0..8 {
        let Some((p, su, sv)) = surf.jet(q) else {
            return linear_fallback();
        };
        let f0 = dot(sub(p, plane_origin), plane_normal);
        let f1 = dot(sub(p, p_lin), d_hat);
        if f0.abs().max(f1.abs()) <= tol {
            break;
        }
        let j00 = dot(plane_normal, su);
        let j01 = dot(plane_normal, sv);
        let j10 = dot(d_hat, su);
        let j11 = dot(d_hat, sv);
        let su_sv_norm = dot(su, su) + dot(sv, sv);
        if !((j00 * j00 + j01 * j01) > PLANE_ROW_SIN2 * su_sv_norm) {
            return linear_fallback();
        }
        let det = j00 * j11 - j01 * j10;
        let j_norm = (j00 * j00 + j01 * j01) * (j10 * j10 + j11 * j11);
        const JAC_RANK_RATIO: f64 = 1.0e-22; // H-3: dimensionless Jacobian rank check
        if !(det * det > JAC_RANK_RATIO * j_norm) {
            return linear_fallback();
        }
        let du = (-f0 * j11 + f1 * j01) / det;
        let dv = (-j00 * f1 + j10 * f0) / det;
        q = surf.clamp_param([q[0] + du, q[1] + dv]);
    }
    let Some((p, su, sv)) = surf.jet(q) else {
        return linear_fallback();
    };
    let f0 = dot(sub(p, plane_origin), plane_normal);
    let f1 = dot(sub(p, p_lin), d_hat);
    let accept_tol = (1.0e-11 * chord_len).max(16.0 * coord_ulp); // H-3: dimensionless Newton acceptance ratio
    if f0.abs().max(f1.abs()) > accept_tol || norm(sub(p, p_lin)) > 2.0 * chord_len + accept_tol {
        return linear_fallback();
    }
    let j00 = dot(plane_normal, su);
    let j01 = dot(plane_normal, sv);
    let j10 = dot(d_hat, su);
    let j11 = dot(d_hat, sv);
    let su_sv_norm = dot(su, su) + dot(sv, sv);
    if !((j00 * j00 + j01 * j01) > PLANE_ROW_SIN2 * su_sv_norm) {
        return linear_fallback();
    }
    let det = j00 * j11 - j01 * j10;
    let j_norm = (j00 * j00 + j01 * j01) * (j10 * j10 + j11 * j11);
    const JAC_RANK_RATIO: f64 = 1.0e-22; // H-3: dimensionless Jacobian rank check
    if !(det * det > JAC_RANK_RATIO * j_norm) {
        return linear_fallback();
    }
    let dq_dt = [(-j01 * chord_len) / det, (j00 * chord_len) / det];
    let dq_lin_2 = dq_lin[0] * dq_lin[0] + dq_lin[1] * dq_lin[1];
    let dq_dt_2 = dq_dt[0] * dq_dt[0] + dq_dt[1] * dq_dt[1];
    const DERIV_BLOWUP_SQ: f64 = 1.0e6; // H-3: dimensionless derivative blow-up guard
    if !dq_dt_2.is_finite() || dq_dt_2 > DERIV_BLOWUP_SQ * (1.0 + dq_lin_2) {
        return linear_fallback();
    }
    let dp_dt = add(scale(su, dq_dt[0]), scale(sv, dq_dt[1]));
    (q, dq_dt, p, dp_dt)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NewtonOutcome {
    Converged,
    TangentHit,
    Fallback,
}

#[allow(clippy::too_many_arguments)]
fn build_checked_pair_strip<'a>(
    surf0: SurfaceEval<'a>,
    q0_a: [f64; 2],
    q0_b: [f64; 2],
    surf1: SurfaceEval<'a>,
    q1_a: [f64; 2],
    q1_b: [f64; 2],
    pa: [f64; 3],
    pb: [f64; 3],
    scale_ref: f64,
    use_first: bool,
) -> Option<EdgeStrip<'a>> {
    let chord_len = norm(sub(pb, pa));
    let (q0m, _, q1m, _, pm, _, outcome_mid, sin2_mid) = solve_surface_surface_newton_checked(
        surf0, q0_a, q0_b, surf1, q1_a, q1_b, pa, pb, scale_ref, 0.5, use_first,
    );
    let _ = (q0m, q1m);
    if outcome_mid == NewtonOutcome::Fallback {
        return None;
    }
    if outcome_mid == NewtonOutcome::Converged {
        let p_lin = [
            0.5 * (pa[0] + pb[0]),
            0.5 * (pa[1] + pb[1]),
            0.5 * (pa[2] + pb[2]),
        ];
        let q0_lin = [0.5 * (q0_a[0] + q0_b[0]), 0.5 * (q0_a[1] + q0_b[1])];
        let q1_lin = [0.5 * (q1_a[0] + q1_b[0]), 0.5 * (q1_a[1] + q1_b[1])];
        let p0_lin = surf0.jet(q0_lin).map(|(p, _, _)| p);
        let p1_lin = surf1.jet(q1_lin).map(|(p, _, _)| p);
        const STRAIGHT_UV_RATIO: f64 = 1.0e-12; // H-3: dimensionless straight-UV chord match
        if let (Some(p0l), Some(p1l)) = (p0_lin, p1_lin) {
            if norm(sub(p0l, p_lin)) <= STRAIGHT_UV_RATIO * chord_len
                && norm(sub(p0l, p1l)) <= STRAIGHT_UV_RATIO * chord_len
                && norm(sub(p0l, pm)) <= STRAIGHT_UV_RATIO * chord_len
            {
                return None;
            }
        }
    }
    const NEAR_TANGENT_SIN2: f64 = 0.02; // H-3: dimensionless near-tangent dihedral threshold (~8 deg)
    const ENDPOINT_GAP_RATIO: f64 = 1.0e-10; // H-3: dimensionless endpoint intersection exactness ratio
    const DRIFT_CHORD_FRAC: f64 = 0.25; // H-3: dimensionless near-tangent drift ratio
    let gap_tol = ENDPOINT_GAP_RATIO * scale_ref;
    let mut endpoints_ok: Option<bool> = None;
    let mut check_probe = |t_val: f64, p: [f64; 3], outcome: NewtonOutcome, sin2: f64| -> bool {
        if outcome == NewtonOutcome::Fallback || outcome != outcome_mid {
            return false;
        }
        if outcome == NewtonOutcome::TangentHit || sin2 <= NEAR_TANGENT_SIN2 {
            let ep_ok = *endpoints_ok.get_or_insert_with(|| {
                let gap_a = match (surf0.jet(q0_a), surf1.jet(q1_a)) {
                    (Some((p0a, _, _)), Some((p1a, _, _))) => norm(sub(p0a, p1a)),
                    _ => f64::INFINITY,
                };
                let gap_b = match (surf0.jet(q0_b), surf1.jet(q1_b)) {
                    (Some((p0b, _, _)), Some((p1b, _, _))) => norm(sub(p0b, p1b)),
                    _ => f64::INFINITY,
                };
                gap_a <= gap_tol && gap_b <= gap_tol
            });
            let p_lin_t = [
                pa[0] + t_val * (pb[0] - pa[0]),
                pa[1] + t_val * (pb[1] - pa[1]),
                pa[2] + t_val * (pb[2] - pa[2]),
            ];
            let drift = norm(sub(p, p_lin_t));
            if !ep_ok || drift > DRIFT_CHORD_FRAC * chord_len {
                return false;
            }
        }
        true
    };
    if !check_probe(0.5, pm, outcome_mid, sin2_mid) {
        return None;
    }
    for t_probe in [0.005, 0.05, 0.25, 0.75, 0.95, 0.995] {
        let (_, _, _, _, pp, _, outcome_p, sin2_p) = solve_surface_surface_newton_checked(
            surf0, q0_a, q0_b, surf1, q1_a, q1_b, pa, pb, scale_ref, t_probe, use_first,
        );
        if !check_probe(t_probe, pp, outcome_p, sin2_p) {
            return None;
        }
    }
    Some(EdgeStrip::SurfacePairCurve {
        surf0,
        q0_a,
        q0_b,
        surf1,
        q1_a,
        q1_b,
        pa,
        pb,
        scale_ref,
        use_first,
    })
}

fn solve_surface_surface_newton(
    surf0: SurfaceEval<'_>,
    q0_a: [f64; 2],
    q0_b: [f64; 2],
    surf1: SurfaceEval<'_>,
    q1_a: [f64; 2],
    q1_b: [f64; 2],
    pa: [f64; 3],
    pb: [f64; 3],
    scale_ref: f64,
    t: f64,
    use_first: bool,
) -> ([f64; 2], [f64; 2], [f64; 2], [f64; 2], [f64; 3], [f64; 3]) {
    let (q0, dq0, q1, dq1, p, dp, _, _) = solve_surface_surface_newton_checked(
        surf0, q0_a, q0_b, surf1, q1_a, q1_b, pa, pb, scale_ref, t, use_first,
    );
    (q0, dq0, q1, dq1, p, dp)
}

fn solve_surface_surface_newton_checked(
    surf0: SurfaceEval<'_>,
    q0_a: [f64; 2],
    q0_b: [f64; 2],
    surf1: SurfaceEval<'_>,
    q1_a: [f64; 2],
    q1_b: [f64; 2],
    pa: [f64; 3],
    pb: [f64; 3],
    _scale_ref: f64,
    t: f64,
    use_first: bool,
) -> (
    [f64; 2],
    [f64; 2],
    [f64; 2],
    [f64; 2],
    [f64; 3],
    [f64; 3],
    NewtonOutcome,
    f64,
) {
    let q0_lin = [
        q0_a[0] + t * (q0_b[0] - q0_a[0]),
        q0_a[1] + t * (q0_b[1] - q0_a[1]),
    ];
    let dq0_lin = [q0_b[0] - q0_a[0], q0_b[1] - q0_a[1]];
    let q1_lin = [
        q1_a[0] + t * (q1_b[0] - q1_a[0]),
        q1_a[1] + t * (q1_b[1] - q1_a[1]),
    ];
    let dq1_lin = [q1_b[0] - q1_a[0], q1_b[1] - q1_a[1]];
    let chord = sub(pb, pa);
    let chord_len = norm(chord);
    let p_lin = add(pa, scale(chord, t));
    let max_c = max_abs_coord(&[pa, pb]);
    let coord_ulp = 16.0 * f64::EPSILON * max_c;
    let accept_tol = (1.0e-11 * chord_len).max(16.0 * coord_ulp); // H-3: dimensionless Newton acceptance ratio
    let tol_exact = (1.0e-12 * chord_len).max(64.0 * coord_ulp); // H-3: dimensionless exact tangent curve ratio
    let linear_side =
        |surf: SurfaceEval<'_>, q_lin: [f64; 2], dq_lin: [f64; 2]| match surf.jet(q_lin) {
            Some((p, su, sv)) => (p, add(scale(su, dq_lin[0]), scale(sv, dq_lin[1]))),
            None => (p_lin, chord),
        };
    let try_tangent_param_curve =
        |tol_gap: f64| -> Option<([f64; 2], [f64; 2], [f64; 2], [f64; 2], [f64; 3], [f64; 3])> {
            if !(t > 0.0 && t < 1.0 && chord_len > MIN_EXTENT) {
                return None;
            }
            let try_proj_0 = || {
                let (p1, dp1) = linear_side(surf1, q1_lin, dq1_lin);
                let (q0_p, dq0_p, p0_on_0) = surf0.project_point_d(p1, dp1, q0_lin)?;
                let gap = norm(sub(p1, p0_on_0));
                (gap <= tol_gap && norm(sub(p1, p_lin)) <= 2.0 * chord_len + tol_gap)
                    .then_some((q0_p, dq0_p, q1_lin, dq1_lin, p1, dp1))
            };
            let try_proj_1 = || {
                let (p0, dp0) = linear_side(surf0, q0_lin, dq0_lin);
                let (q1_p, dq1_p, p1_on_1) = surf1.project_point_d(p0, dp0, q1_lin)?;
                let gap = norm(sub(p0, p1_on_1));
                (gap <= tol_gap && norm(sub(p0, p_lin)) <= 2.0 * chord_len + tol_gap)
                    .then_some((q0_lin, dq0_lin, q1_p, dq1_p, p0, dp0))
            };
            if use_first {
                try_proj_0().or_else(try_proj_1)
            } else {
                try_proj_1().or_else(try_proj_0)
            }
        };
    let linear_fallback = || {
        let (p0, dp0) = linear_side(surf0, q0_lin, dq0_lin);
        let (p1, dp1) = linear_side(surf1, q1_lin, dq1_lin);
        let (p_fb, dp_fb) = if use_first { (p0, dp0) } else { (p1, dp1) };
        (
            q0_lin,
            dq0_lin,
            q1_lin,
            dq1_lin,
            p_fb,
            dp_fb,
            NewtonOutcome::Fallback,
            0.0,
        )
    };
    if t <= 0.0 || t >= 1.0 || !(chord_len > MIN_EXTENT) {
        return linear_fallback();
    }
    const TANGENT_NORMALS_SIN2: f64 = 1.0e-12; // H-3: dimensionless surface tangent check
    let d_hat = scale(chord, 1.0 / chord_len);
    let tol = (1.0e-14 * chord_len).max(4.0 * f64::EPSILON * max_c); // H-3: dimensionless Newton convergence ratio
    let mut q0 = q0_lin;
    let mut q1 = q1_lin;
    let (Some(mut j0), Some(mut j1)) = (surf0.jet(q0), surf1.jet(q1)) else {
        return linear_fallback();
    };
    {
        let n0 = cross(j0.1, j0.2);
        let n1 = cross(j1.1, j1.2);
        let cr_n = cross(n0, n1);
        if dot(cr_n, cr_n) <= TANGENT_NORMALS_SIN2 * dot(n0, n0) * dot(n1, n1) {
            if let Some((a, b, c, d, e, f)) = try_tangent_param_curve(tol_exact) {
                return (a, b, c, d, e, f, NewtonOutcome::TangentHit, 0.0);
            }
        }
    }
    for iter in 0..24 {
        if iter > 0 {
            let (Some(nj0), Some(nj1)) = (surf0.jet(q0), surf1.jet(q1)) else {
                return linear_fallback();
            };
            j0 = nj0;
            j1 = nj1;
        }
        let (p0, su0, sv0) = j0;
        let (p1, su1, sv1) = j1;
        let r = [
            p0[0] - p1[0],
            p0[1] - p1[1],
            p0[2] - p1[2],
            dot(sub(p0, p_lin), d_hat),
        ];
        if r.iter().fold(0.0_f64, |m, v| m.max(v.abs())) <= tol {
            break;
        }
        let jac = [
            [su0[0], sv0[0], -su1[0], -sv1[0]],
            [su0[1], sv0[1], -su1[1], -sv1[1]],
            [su0[2], sv0[2], -su1[2], -sv1[2]],
            [dot(d_hat, su0), dot(d_hat, sv0), 0.0, 0.0],
        ];
        let Some(delta) = solve_4x4(jac, [-r[0], -r[1], -r[2], -r[3]]) else {
            if let Some((a, b, c, d, e, f)) = try_tangent_param_curve(accept_tol) {
                return (a, b, c, d, e, f, NewtonOutcome::TangentHit, 0.0);
            }
            return linear_fallback();
        };
        q0 = surf0.clamp_param([q0[0] + delta[0], q0[1] + delta[1]]);
        q1 = surf1.clamp_param([q1[0] + delta[2], q1[1] + delta[3]]);
    }
    let (Some((p0, su0, sv0)), Some((p1, su1, sv1))) = (surf0.jet(q0), surf1.jet(q1)) else {
        return linear_fallback();
    };
    let res_gap = norm(sub(p0, p1));
    let res_plane = dot(sub(p0, p_lin), d_hat).abs();
    let n0 = cross(su0, sv0);
    let n1 = cross(su1, sv1);
    let cr_n = cross(n0, n1);
    let n_prod = dot(n0, n0) * dot(n1, n1);
    let sin2 = if n_prod > 0.0 {
        dot(cr_n, cr_n) / n_prod
    } else {
        0.0
    };
    if res_gap > accept_tol
        || res_plane > accept_tol
        || norm(sub(p0, p_lin)) > 2.0 * chord_len + accept_tol
        || dot(cr_n, cr_n) <= TANGENT_NORMALS_SIN2 * n_prod
    {
        if let Some((a, b, c, d, e, f)) = try_tangent_param_curve(accept_tol) {
            return (a, b, c, d, e, f, NewtonOutcome::TangentHit, sin2);
        }
        return linear_fallback();
    }
    let jac = [
        [su0[0], sv0[0], -su1[0], -sv1[0]],
        [su0[1], sv0[1], -su1[1], -sv1[1]],
        [su0[2], sv0[2], -su1[2], -sv1[2]],
        [dot(d_hat, su0), dot(d_hat, sv0), 0.0, 0.0],
    ];
    let Some(deriv) = solve_4x4(jac, [0.0, 0.0, 0.0, chord_len]) else {
        if let Some((a, b, c, d, e, f)) = try_tangent_param_curve(accept_tol) {
            return (a, b, c, d, e, f, NewtonOutcome::TangentHit, sin2);
        }
        return linear_fallback();
    };
    let dq0_dt = [deriv[0], deriv[1]];
    let dq1_dt = [deriv[2], deriv[3]];
    const DERIV_BLOWUP_SQ: f64 = 1.0e6; // H-3: dimensionless derivative blow-up guard
    let dq0_lin_2 = dq0_lin[0] * dq0_lin[0] + dq0_lin[1] * dq0_lin[1];
    let dq0_2 = dq0_dt[0] * dq0_dt[0] + dq0_dt[1] * dq0_dt[1];
    let dq1_lin_2 = dq1_lin[0] * dq1_lin[0] + dq1_lin[1] * dq1_lin[1];
    let dq1_2 = dq1_dt[0] * dq1_dt[0] + dq1_dt[1] * dq1_dt[1];
    if !dq0_2.is_finite()
        || !dq1_2.is_finite()
        || dq0_2 > DERIV_BLOWUP_SQ * (1.0 + dq0_lin_2)
        || dq1_2 > DERIV_BLOWUP_SQ * (1.0 + dq1_lin_2)
    {
        if let Some((a, b, c, d, e, f)) = try_tangent_param_curve(accept_tol) {
            return (a, b, c, d, e, f, NewtonOutcome::TangentHit, sin2);
        }
        return linear_fallback();
    }
    let dp_dt = add(scale(su0, dq0_dt[0]), scale(sv0, dq0_dt[1]));
    (
        q0,
        dq0_dt,
        q1,
        dq1_dt,
        p0,
        dp_dt,
        NewtonOutcome::Converged,
        sin2,
    )
}

fn wrap_pi(d: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let r = d.rem_euclid(tau);
    if r > std::f64::consts::PI {
        r - tau
    } else {
        r
    }
}

impl<'a> EdgeStrip<'a> {
    fn eval_chart_d(&self, t: f64) -> ([f64; 2], [f64; 2]) {
        match self {
            Self::NetEdge { ua, ub, .. } => (
                [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])],
                [ub[0] - ua[0], ub[1] - ua[1]],
            ),
            Self::Chart { a, b, .. } => (
                [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
                [b[0] - a[0], b[1] - a[1]],
            ),
            Self::SurfacePlaneCurve {
                surf,
                qa,
                qb,
                pa,
                pb,
                plane_origin,
                plane_normal,
                scale_ref,
            } => {
                let (q, dq, _, _) = solve_surface_plane_newton(
                    *surf,
                    *qa,
                    *qb,
                    *pa,
                    *pb,
                    *plane_origin,
                    *plane_normal,
                    *scale_ref,
                    t,
                );
                (q, dq)
            }
            Self::SurfacePairCurve {
                surf0,
                q0_a,
                q0_b,
                surf1,
                q1_a,
                q1_b,
                pa,
                pb,
                scale_ref,
                use_first,
            } => {
                let tc = if *use_first { t } else { 1.0 - t };
                let (q0, dq0, q1, dq1, _, _) = solve_surface_surface_newton(
                    *surf0, *q0_a, *q0_b, *surf1, *q1_a, *q1_b, *pa, *pb, *scale_ref, tc,
                    *use_first,
                );
                if *use_first {
                    (q0, dq0)
                } else {
                    (q1, [-dq1[0], -dq1[1]])
                }
            }
            Self::SameSurfaceChartCurve {
                chart,
                qa,
                qb,
                pa,
                pb,
                seam_net,
            } => {
                let q_lin = [qa[0] + t * (qb[0] - qa[0]), qa[1] + t * (qb[1] - qa[1])];
                if let Some((net, ua, ub)) = seam_net {
                    let uv = [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])];
                    if let Some((p, su, sv)) = eval_net_jet_uv_fast(net, uv) {
                        let dp = add(scale(su, ub[0] - ua[0]), scale(sv, ub[1] - ua[1]));
                        if let Some((q, dq)) = chart.project_point_d(p, dp, q_lin) {
                            return (q, dq);
                        }
                    }
                }
                if matches!(chart.kind, ChartKind::Sphere { .. }) {
                    let (p, dp) = sphere_slerp_d(chart.origin, *pa, *pb, t);
                    if let Some((q, dq)) = chart.project_point_d(p, dp, q_lin) {
                        return (q, dq);
                    }
                }
                (q_lin, [qb[0] - qa[0], qb[1] - qa[1]])
            }
            Self::Segment { .. } => ([t, 0.0], [1.0, 0.0]),
        }
    }

    /// Point and derivative with respect to `t`.
    fn eval_d(&self, t: f64) -> ([f64; 3], [f64; 3]) {
        match self {
            Self::Segment { a, b, .. } => (self.eval(t), sub(*b, *a)),
            Self::NetEdge { net, ua, ub } => {
                let uv = [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])];
                match eval_net_jet_uv_fast(net, uv) {
                    Some((p, su, sv)) => {
                        (p, add(scale(su, ub[0] - ua[0]), scale(sv, ub[1] - ua[1])))
                    }
                    None => (self.eval(t), [0.0; 3]),
                }
            }
            Self::Chart { chart, a, b } => {
                let q = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                let (p, d_theta, d_x) = chart.jet(q);
                (p, add(scale(d_theta, b[0] - a[0]), scale(d_x, b[1] - a[1])))
            }
            Self::SurfacePlaneCurve {
                surf,
                qa,
                qb,
                pa,
                pb,
                plane_origin,
                plane_normal,
                scale_ref,
            } => {
                let (_, _, p, dp) = solve_surface_plane_newton(
                    *surf,
                    *qa,
                    *qb,
                    *pa,
                    *pb,
                    *plane_origin,
                    *plane_normal,
                    *scale_ref,
                    t,
                );
                (p, dp)
            }
            Self::SurfacePairCurve {
                surf0,
                q0_a,
                q0_b,
                surf1,
                q1_a,
                q1_b,
                pa,
                pb,
                scale_ref,
                use_first,
            } => {
                let tc = if *use_first { t } else { 1.0 - t };
                let (_, _, _, _, p, dp) = solve_surface_surface_newton(
                    *surf0, *q0_a, *q0_b, *surf1, *q1_a, *q1_b, *pa, *pb, *scale_ref, tc,
                    *use_first,
                );
                if *use_first {
                    (p, dp)
                } else {
                    (p, scale(dp, -1.0))
                }
            }
            Self::SameSurfaceChartCurve {
                chart,
                qa,
                qb,
                pa,
                pb,
                seam_net,
            } => {
                if let Some((net, ua, ub)) = seam_net {
                    let uv = [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])];
                    if let Some((p, su, sv)) = eval_net_jet_uv_fast(net, uv) {
                        return (p, add(scale(su, ub[0] - ua[0]), scale(sv, ub[1] - ua[1])));
                    }
                }
                if matches!(chart.kind, ChartKind::Sphere { .. }) {
                    return sphere_slerp_d(chart.origin, *pa, *pb, t);
                }
                let q = [qa[0] + t * (qb[0] - qa[0]), qa[1] + t * (qb[1] - qa[1])];
                let (p, d_theta, d_x) = chart.jet(q);
                (
                    p,
                    add(scale(d_theta, qb[0] - qa[0]), scale(d_x, qb[1] - qa[1])),
                )
            }
        }
    }

    fn eval(&self, t: f64) -> [f64; 3] {
        match self {
            Self::Segment { a, b, .. } => [
                a[0] + t * (b[0] - a[0]),
                a[1] + t * (b[1] - a[1]),
                a[2] + t * (b[2] - a[2]),
            ],
            Self::NetEdge { net, ua, ub } => {
                let uv = [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])];
                net.eval_uv(uv).unwrap_or([0.0; 3])
            }
            Self::Chart { chart, a, b } => {
                chart
                    .jet([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])])
                    .0
            }
            _ => self.eval_d(t).0,
        }
    }
}

fn sphere_slerp_d(center: [f64; 3], pa: [f64; 3], pb: [f64; 3], t: f64) -> ([f64; 3], [f64; 3]) {
    let va = sub(pa, center);
    let vb = sub(pb, center);
    let ra = norm(va);
    let rb = norm(vb);
    let r = 0.5 * (ra + rb);
    let (Some(ua), Some(ub)) = (normalize(va), normalize(vb)) else {
        let d = sub(pb, pa);
        return (add(pa, scale(d, t)), d);
    };
    let cos_w = dot(ua, ub).clamp(-1.0, 1.0);
    let omega = cos_w.acos();
    const SLERP_SMALL_ANGLE: f64 = 1.0e-7; // H-3: dimensionless small-angle slerp threshold
    if omega <= SLERP_SMALL_ANGLE {
        let d = sub(pb, pa);
        let p_lin = add(va, scale(d, t));
        let l = norm(p_lin);
        if l > MIN_EXTENT {
            let u = scale(p_lin, 1.0 / l);
            let dp = scale(sub(d, scale(u, dot(d, u))), r / l);
            return (add(center, scale(u, r)), dp);
        }
        return (add(pa, scale(d, t)), d);
    }
    let sin_w = omega.sin();
    let s0 = ((1.0 - t) * omega).sin() / sin_w;
    let s1 = (t * omega).sin() / sin_w;
    let ds0 = -omega * ((1.0 - t) * omega).cos() / sin_w;
    let ds1 = omega * (t * omega).cos() / sin_w;
    let u = add(scale(ua, s0), scale(ub, s1));
    let du = add(scale(ua, ds0), scale(ub, ds1));
    (add(center, scale(u, r)), scale(du, r))
}

/// An analytic surface of revolution with a right-handed frame `(e1, e2,
/// axis)` and chart `(theta, x)`:
/// - `Cylinder`: `origin + r rho(theta) + x axis`
/// - `Cone`: `origin + x (cos b axis + sin b rho(theta))` (`x >= 0` slant)
/// - `Sphere`: `origin + R (cos x rho(theta) + sin x axis)` (`x = phi in [-pi/2, pi/2]`)
/// - `Torus`: `origin + (R + r cos x) rho(theta) + r sin x axis` (`x = v`)
#[derive(Clone, Copy)]
struct AnalyticChart {
    origin: [f64; 3],
    axis: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
    kind: ChartKind,
}

#[derive(Clone, Copy)]
enum ChartKind {
    Cylinder {
        radius: f64,
    },
    Cone {
        half_angle: f64,
    },
    Sphere {
        radius: f64,
        outward_radial: bool,
    },
    Torus {
        major_radius: f64,
        minor_radius: f64,
        outward_radial: bool,
    },
}

struct ChartLoop {
    coords: Vec<[f64; 2]>,
    delta_theta: f64,
    seg_to_edge: Vec<Option<usize>>,
}

impl ChartLoop {
    fn seg_end(&self, s: usize) -> [f64; 2] {
        if s + 1 < self.coords.len() {
            self.coords[s + 1]
        } else {
            [self.coords[0][0] + self.delta_theta, self.coords[0][1]]
        }
    }
}

struct ChartMeasure {
    flux: f64,
    area: f64,
}

/// How far, relative to a face's size, its net may sit off the surface its
/// closed-form flux integrates (H-3: rounding of an exact conic net is
/// ~1e-13 of its size; a recognized-but-different surface is 1e-5 off).
const CHART_FIT: f64 = 1.0e-9; // H-3: dimensionless chart fit ratio

fn build_frame(axis: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let seed = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = normalize(sub(seed, scale(axis, dot(seed, axis))))?;
    let e2 = cross(axis, e1);
    Some((e1, e2))
}

impl AnalyticChart {
    fn of(carrier: &FaceCarrier) -> Option<Self> {
        let (origin, axis, kind) = match carrier {
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            } => (*origin, *axis, ChartKind::Cylinder { radius: *radius }),
            FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                ..
            } => (
                *apex,
                *axis,
                ChartKind::Cone {
                    half_angle: *half_angle,
                },
            ),
            FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                ..
            } => (
                *center,
                [0.0, 0.0, 1.0],
                ChartKind::Sphere {
                    radius: *radius,
                    outward_radial: *outward_radial,
                },
            ),
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                outward_radial,
                ..
            } => {
                if !(*minor_radius > 0.0 && *major_radius > *minor_radius) {
                    return None;
                }
                (
                    *center,
                    *axis,
                    ChartKind::Torus {
                        major_radius: *major_radius,
                        minor_radius: *minor_radius,
                        outward_radial: *outward_radial,
                    },
                )
            }
            _ => return None,
        };
        let axis = normalize(axis)?;
        if let Some(net) = carrier.rational_net() {
            let mut samples = Vec::with_capacity(49);
            for iu in 0..=6 {
                for iv in 0..=6 {
                    samples.push(net.eval_uv([iu as f64 / 6.0, iv as f64 / 6.0])?);
                }
            }
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &samples {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let size = norm(sub(hi, lo));
            let residual = |p: [f64; 3]| {
                let rel = sub(p, origin);
                let along = dot(rel, axis);
                let radial = norm(sub(rel, scale(axis, along)));
                match kind {
                    ChartKind::Cylinder { radius } => (radius - radial).abs(),
                    ChartKind::Cone { half_angle } => {
                        let (s, c) = half_angle.sin_cos();
                        (radial * c - along.abs() * s).abs()
                    }
                    ChartKind::Sphere { radius, .. } => (norm(rel) - radius).abs(),
                    ChartKind::Torus {
                        major_radius,
                        minor_radius,
                        ..
                    } => ((radial - major_radius).hypot(along) - minor_radius).abs(),
                }
            };
            let max_c = max_abs_coord(&samples).max(max_abs_coord(&[origin]));
            let arith = 32.0 * f64::EPSILON * max_c;
            let band = (CHART_FIT * size.max(MIN_EXTENT)).max(arith);
            if samples.iter().any(|p| residual(*p) > band) {
                super::witness::event("result_table", "chart_fit_rejected"); // @witness(result_table.chart_fit_rejected)
                return None;
            }
        }
        let (e1, e2) = build_frame(axis)?;
        Some(Self {
            origin,
            axis,
            e1,
            e2,
            kind,
        })
    }

    /// Adjusts `axis` for this specific face: turns a cone axis to the active
    /// nappe (using the vertex furthest from the apex) and chooses a sphere
    /// pole axis avoiding all boundary vertices and edge midpoints.
    fn of_face(self, pts: &[[f64; 3]], face: &ResultFace) -> Option<Self> {
        let mut chart = self;
        match self.kind {
            ChartKind::Cone { .. } => {
                let mut best_along = 0.0_f64;
                let mut best_signed = 0.0_f64;
                for &vi in &face.outer {
                    let p = *pts.get(vi)?;
                    let a = dot(sub(p, self.origin), self.axis);
                    if a.abs() > best_along {
                        best_along = a.abs();
                        best_signed = a;
                    }
                }
                if best_signed < 0.0 {
                    chart.axis = scale(self.axis, -1.0);
                    chart.e2 = cross(chart.axis, chart.e1);
                }
            }
            ChartKind::Sphere { .. } => {
                let mut dirs: Vec<[f64; 3]> = Vec::new();
                for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
                    let m = lp.len();
                    for k in 0..m {
                        let a = *pts.get(lp[k])?;
                        let b = *pts.get(lp[(k + 1) % m])?;
                        if let Some(da) = normalize(sub(a, self.origin)) {
                            dirs.push(da);
                            if let Some(db) = normalize(sub(b, self.origin)) {
                                if let Some(dm) = normalize(add(da, db)) {
                                    dirs.push(dm);
                                }
                            }
                        }
                    }
                }
                if !dirs.is_empty() {
                    let s3 = 1.0 / 3.0_f64.sqrt();
                    let mut cands: Vec<[f64; 3]> = vec![
                        [0.0, 0.0, 1.0],
                        [1.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0],
                        [s3, s3, s3],
                        [s3, s3, -s3],
                        [s3, -s3, s3],
                        [-s3, s3, s3],
                    ];
                    let sum_outer = face.outer.iter().fold([0.0; 3], |acc, &vi| {
                        pts.get(vi)
                            .and_then(|p| normalize(sub(*p, self.origin)))
                            .map_or(acc, |d| add(acc, d))
                    });
                    if let Some(oc) = normalize(sum_outer) {
                        cands.push(oc);
                        cands.push(neg(oc));
                        if let Some((o1, o2)) = build_frame(oc) {
                            cands.push(o1);
                            cands.push(o2);
                        }
                    }
                    for h in &face.holes {
                        let sum_h = h.iter().fold([0.0; 3], |acc, &vi| {
                            pts.get(vi)
                                .and_then(|p| normalize(sub(*p, self.origin)))
                                .map_or(acc, |d| add(acc, d))
                        });
                        if let Some(hc) = normalize(sum_h) {
                            cands.push(hc);
                        }
                    }
                    let mut best_axis = chart.axis;
                    let mut best_clear = -1.0_f64;
                    for cand in cands {
                        let min_sin = dirs
                            .iter()
                            .map(|&d| norm(cross(d, cand)))
                            .fold(f64::INFINITY, f64::min);
                        if min_sin > best_clear {
                            best_clear = min_sin;
                            best_axis = cand;
                        }
                    }
                    if let Some((e1, e2)) = build_frame(best_axis) {
                        chart.axis = best_axis;
                        chart.e1 = e1;
                        chart.e2 = e2;
                    }
                }
            }
            ChartKind::Cylinder { .. } => {
                let mut sum = [0.0_f64; 3];
                let mut count = 0usize;
                for &vi in &face.outer {
                    if let Some(&p) = pts.get(vi) {
                        sum = add(sum, p);
                        count += 1;
                    }
                }
                if count > 0 {
                    let fc = scale(sum, 1.0 / count as f64);
                    chart.origin = add(
                        self.origin,
                        scale(self.axis, dot(sub(fc, self.origin), self.axis)),
                    );
                }
            }
            ChartKind::Torus { .. } => {}
        }
        Some(chart)
    }

    /// The point at `(theta, x)` and its two partial derivatives.
    fn jet(&self, q: [f64; 2]) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let (theta, x) = (q[0], q[1]);
        let (sin_t, cos_t) = theta.sin_cos();
        let rho = add(scale(self.e1, cos_t), scale(self.e2, sin_t));
        let rho_d = add(scale(self.e1, -sin_t), scale(self.e2, cos_t));
        match self.kind {
            ChartKind::Cylinder { radius } => (
                add(add(self.origin, scale(rho, radius)), scale(self.axis, x)),
                scale(rho_d, radius),
                self.axis,
            ),
            ChartKind::Cone { half_angle } => {
                let (sin_b, cos_b) = half_angle.sin_cos();
                let generator = add(scale(self.axis, cos_b), scale(rho, sin_b));
                (
                    add(self.origin, scale(generator, x)),
                    scale(rho_d, x * sin_b),
                    generator,
                )
            }
            ChartKind::Sphere { radius, .. } => {
                let (sin_p, cos_p) = x.sin_cos();
                let n_hat = add(scale(rho, cos_p), scale(self.axis, sin_p));
                let dp_dphi = add(scale(rho, -sin_p), scale(self.axis, cos_p));
                (
                    add(self.origin, scale(n_hat, radius)),
                    scale(rho_d, radius * cos_p),
                    scale(dp_dphi, radius),
                )
            }
            ChartKind::Torus {
                major_radius,
                minor_radius,
                ..
            } => {
                let (sin_v, cos_v) = x.sin_cos();
                let r_ring = major_radius + minor_radius * cos_v;
                let p = add(
                    self.origin,
                    add(scale(rho, r_ring), scale(self.axis, minor_radius * sin_v)),
                );
                let dp_dtheta = scale(rho_d, r_ring);
                let dp_dv = add(
                    scale(rho, -minor_radius * sin_v),
                    scale(self.axis, minor_radius * cos_v),
                );
                (p, dp_dtheta, dp_dv)
            }
        }
    }

    /// Projects a 3D point `p` and tangent `dp` onto `(theta, x)` unwrapped near `q_seed`.
    fn project_point_d(
        &self,
        p: [f64; 3],
        dp: [f64; 3],
        q_seed: [f64; 2],
    ) -> Option<([f64; 2], [f64; 2])> {
        let d = sub(p, self.origin);
        let x1 = dot(d, self.e1);
        let x2 = dot(d, self.e2);
        let xa = dot(d, self.axis);
        let dx1 = dot(dp, self.e1);
        let dx2 = dot(dp, self.e2);
        let dxa = dot(dp, self.axis);
        let r_xy2 = x1 * x1 + x2 * x2;
        if !(r_xy2 > MIN_EXTENT * MIN_EXTENT) {
            return None;
        }
        let raw_t = x2.atan2(x1);
        let theta = q_seed[0] + wrap_pi(raw_t - q_seed[0]);
        let dtheta = (x1 * dx2 - x2 * dx1) / r_xy2;
        let r_xy = r_xy2.sqrt();
        let (x, dx) = match self.kind {
            ChartKind::Cylinder { .. } => (xa, dxa),
            ChartKind::Cone { .. } => {
                let r = norm(d);
                if !(r > MIN_EXTENT) {
                    return None;
                }
                (r, dot(d, dp) / r)
            }
            ChartKind::Sphere { .. } => {
                let r = norm(d);
                if !(r > MIN_EXTENT) {
                    return None;
                }
                let phi = (xa / r).clamp(-1.0, 1.0).asin();
                let dr = dot(d, dp) / r;
                let dphi = (dxa * r - xa * dr) / (r * r_xy);
                (phi, dphi)
            }
            ChartKind::Torus { major_radius, .. } => {
                let u = r_xy - major_radius;
                let den = u * u + xa * xa;
                if !(den > MIN_EXTENT * MIN_EXTENT) {
                    return None;
                }
                let raw_v = xa.atan2(u);
                let v = q_seed[1] + wrap_pi(raw_v - q_seed[1]);
                let dr_xy = (x1 * dx1 + x2 * dx2) / r_xy;
                let dv = (u * dxa - xa * dr_xy) / den;
                (v, dv)
            }
        };
        Some(([theta, x], [dtheta, dx]))
    }

    /// Exact `(G_flux, G_area)` primitives w.r.t. the `x` parameter so
    /// `signed_area = -oint G_area dtheta` and `flux = -oint G_flux dtheta`.
    fn green_primitives(&self, q: [f64; 2], o: [f64; 3]) -> (f64, f64) {
        let (theta, x) = (q[0], q[1]);
        let (sin_t, cos_t) = theta.sin_cos();
        let c1 = dot(o, self.e1);
        let c2 = dot(o, self.e2);
        let ca = dot(o, self.axis);
        let o_rho = c1 * cos_t + c2 * sin_t;
        match self.kind {
            ChartKind::Cylinder { radius } => (radius * x * (radius + o_rho), radius * x),
            ChartKind::Cone { half_angle } => {
                let (sin_b, cos_b) = half_angle.sin_cos();
                let factor = 0.5 * x * x * sin_b;
                (factor * (cos_b * o_rho - sin_b * ca), factor)
            }
            ChartKind::Sphere { radius, .. } => {
                let (sin_p, cos_p) = x.sin_cos();
                let r2 = radius * radius;
                let g_area = r2 * sin_p;
                let g_flux = r2
                    * (radius * sin_p + 0.5 * (o_rho * (x + sin_p * cos_p) + ca * sin_p * sin_p));
                (g_flux, g_area)
            }
            ChartKind::Torus {
                major_radius,
                minor_radius,
                ..
            } => {
                let (sin_v, cos_v) = x.sin_cos();
                let r = minor_radius;
                let big_r = major_radius;
                let a_u = big_r + o_rho;
                let g_area = r * (big_r * x + r * sin_v);
                let g_flux = r
                    * (r * big_r * x
                        + (r * r + big_r * a_u) * sin_v
                        + 0.5 * r * a_u * (x + sin_v * cos_v)
                        + big_r * ca * (1.0 - cos_v)
                        + 0.5 * r * ca * sin_v * sin_v);
                (g_flux, g_area)
            }
        }
    }

    /// Unwrapped chart loops with continuous `theta`, axis-encircling winding
    /// tracking (`delta_theta`), and cone apex blow-up `(theta_in, 0) -> (theta_out, 0)`.
    fn loops_unwrapped(&self, pts: &[[f64; 3]], face: &ResultFace) -> Option<Vec<ChartLoop>> {
        let tau = std::f64::consts::TAU;
        let face_pts: Vec<[f64; 3]> = face
            .outer
            .iter()
            .chain(face.holes.iter().flatten())
            .filter_map(|&vi| pts.get(vi).copied())
            .collect();
        let face_span = centroid_diameter(face_pts.iter())
            .filter(|s| *s > 0.0)
            .unwrap_or_else(|| local_span(&face_pts));
        let arith = ArithmeticBound::of_coords(&face_pts).as_f64();
        let apex_tol = (1.0e-8 * face_span.max(MIN_EXTENT)).max(arith); // H-3: dimensionless cone apex ratio

        let mut reference: Option<f64> = None;
        let mut out = Vec::with_capacity(1 + face.holes.len());
        for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
            let n = lp.len();
            if n < 3 {
                return None;
            }
            let mut raw_theta = Vec::with_capacity(n);
            let mut x_vals = Vec::with_capacity(n);
            let mut is_apex = vec![false; n];
            for (k, &vi) in lp.iter().enumerate() {
                let d = sub(*pts.get(vi)?, self.origin);
                let along = dot(d, self.axis);
                let x1 = dot(d, self.e1);
                let x2 = dot(d, self.e2);
                let raw = x2.atan2(x1);
                match self.kind {
                    ChartKind::Cylinder { .. } => {
                        raw_theta.push(raw);
                        x_vals.push(along);
                    }
                    ChartKind::Cone { .. } => {
                        let slant = norm(d);
                        if along < -apex_tol {
                            return None;
                        }
                        if slant <= apex_tol {
                            is_apex[k] = true;
                            raw_theta.push(0.0);
                            x_vals.push(0.0);
                        } else {
                            raw_theta.push(raw);
                            x_vals.push(slant);
                        }
                    }
                    ChartKind::Sphere { .. } => {
                        let slant = norm(d);
                        if slant <= apex_tol || x1.hypot(x2) <= apex_tol {
                            return None;
                        }
                        let phi = (along / slant).clamp(-1.0, 1.0).asin();
                        raw_theta.push(raw);
                        x_vals.push(phi);
                    }
                    ChartKind::Torus { major_radius, .. } => {
                        let rho = x1.hypot(x2);
                        if rho <= apex_tol {
                            return None;
                        }
                        let v = along.atan2(rho - major_radius);
                        raw_theta.push(raw);
                        x_vals.push(v);
                    }
                }
            }

            if let Some(first_apex) = is_apex.iter().position(|&a| a) {
                let mut start_pos = None;
                for step in 1..n {
                    let cand = (first_apex + step) % n;
                    if !is_apex[cand] {
                        start_pos = Some(cand);
                        break;
                    }
                }
                let start_pos = start_pos?;
                let mut coords = Vec::with_capacity(n + 2);
                let mut seg_to_edge = Vec::with_capacity(n + 2);
                let mut prev_theta: Option<f64> = None;
                let mut step = 0usize;
                while step < n {
                    let pos = (start_pos + step) % n;
                    if !is_apex[pos] {
                        let theta = match prev_theta {
                            Some(p) => p + wrap_pi(raw_theta[pos] - p),
                            None => match reference {
                                Some(r) => r + wrap_pi(raw_theta[pos] - r),
                                None => raw_theta[pos],
                            },
                        };
                        reference.get_or_insert(theta);
                        prev_theta = Some(theta);
                        coords.push([theta, x_vals[pos]]);
                        seg_to_edge.push(Some(pos));
                        step += 1;
                    } else {
                        let theta_in = prev_theta?;
                        let mut last_apex = pos;
                        while step + 1 < n {
                            let next_pos = (start_pos + step + 1) % n;
                            if is_apex[next_pos] {
                                last_apex = next_pos;
                                step += 1;
                            } else {
                                break;
                            }
                        }
                        let next_non_apex = (last_apex + 1) % n;
                        let theta_out = if next_non_apex == start_pos {
                            coords[0][0]
                        } else if let Some(r) = reference {
                            r + wrap_pi(raw_theta[next_non_apex] - r)
                        } else {
                            raw_theta[next_non_apex]
                        };
                        coords.push([theta_in, 0.0]);
                        seg_to_edge.push(None);
                        coords.push([theta_out, 0.0]);
                        seg_to_edge.push(Some(last_apex));
                        prev_theta = Some(theta_out);
                        step += 1;
                    }
                }
                if coords.len() < 3 {
                    return None;
                }
                out.push(ChartLoop {
                    coords,
                    delta_theta: 0.0,
                    seg_to_edge,
                });
            } else {
                let mut coords = Vec::with_capacity(n);
                let mut prev_theta: Option<f64> = None;
                let mut prev_v: Option<f64> = None;
                for k in 0..n {
                    let theta = match prev_theta {
                        Some(p) => p + wrap_pi(raw_theta[k] - p),
                        None => match reference {
                            Some(r) => r + wrap_pi(raw_theta[k] - r),
                            None => raw_theta[k],
                        },
                    };
                    reference.get_or_insert(theta);
                    prev_theta = Some(theta);
                    let x = if matches!(self.kind, ChartKind::Torus { .. }) {
                        let v = match prev_v {
                            Some(pv) => pv + wrap_pi(x_vals[k] - pv),
                            None => x_vals[k],
                        };
                        prev_v = Some(v);
                        v
                    } else {
                        x_vals[k]
                    };
                    coords.push([theta, x]);
                }
                if matches!(self.kind, ChartKind::Torus { .. }) {
                    let v_close = coords[n - 1][1] + wrap_pi(x_vals[0] - coords[n - 1][1]);
                    const POLOIDAL_CLOSURE_TOL: f64 = 1.0e-6; // H-3: dimensionless poloidal closure check
                    if (v_close - coords[0][1]).abs() > POLOIDAL_CLOSURE_TOL {
                        return None;
                    }
                }
                let theta_close = coords[n - 1][0] + wrap_pi(raw_theta[0] - coords[n - 1][0]);
                let raw_delta = theta_close - coords[0][0];
                let turns = (raw_delta / tau).round();
                const WINDING_CLOSURE_TOL: f64 = 1.0e-6; // H-3: dimensionless winding closure check
                if (raw_delta / tau - turns).abs() > WINDING_CLOSURE_TOL {
                    return None;
                }
                let delta_theta = turns * tau;
                out.push(ChartLoop {
                    coords,
                    delta_theta,
                    seg_to_edge: (0..n).map(Some).collect(),
                });
            }
        }
        if let ChartKind::Torus {
            major_radius,
            minor_radius,
            outward_radial,
        } = self.kind
        {
            if out.len() >= 2 {
                let v_bounds = |lp: &ChartLoop| -> (f64, f64) {
                    let mut lo = f64::INFINITY;
                    let mut hi = f64::NEG_INFINITY;
                    for c in &lp.coords {
                        lo = lo.min(c[1]);
                        hi = hi.max(c[1]);
                    }
                    (lo, hi)
                };
                let (v0_lo, v0_hi) = v_bounds(&out[0]);
                let v0_mid = 0.5 * (v0_lo + v0_hi);
                let torus_loop_signed_area = |lp: &ChartLoop| -> f64 {
                    let m = lp.coords.len();
                    let mut sa = 0.0;
                    for s in 0..m {
                        let a = lp.coords[s];
                        let b = lp.seg_end(s);
                        let dt = b[0] - a[0];
                        let vm = 0.5 * (a[1] + b[1]);
                        sa += -dt * minor_radius * (major_radius * vm + minor_radius * vm.sin());
                    }
                    sa
                };
                let shift_loop_v = |lp: &mut ChartLoop, dv: f64| {
                    for c in &mut lp.coords {
                        c[1] += dv;
                    }
                };
                let target_sign = if outward_radial { 1.0 } else { -1.0 };
                let full_area = tau * minor_radius * tau * major_radius;
                const POLOIDAL_LOOP_ZERO_THETA: f64 = 1.0e-6; // H-3: dimensionless zero-turn threshold
                const POLOIDAL_SPAN_SLACK: f64 = 1.0e-3; // H-3: dimensionless 2pi poloidal span slack
                for k in 1..out.len() {
                    let (vk_lo, vk_hi) = v_bounds(&out[k]);
                    let vk_mid = 0.5 * (vk_lo + vk_hi);
                    let m_near = ((v0_mid - vk_mid) / tau).round();
                    if out[k].delta_theta.abs() < POLOIDAL_LOOP_ZERO_THETA {
                        shift_loop_v(&mut out[k], m_near * tau);
                    } else {
                        let base_sa: f64 = out
                            .iter()
                            .enumerate()
                            .filter(|&(idx, _)| idx != k)
                            .map(|(_, lp)| torus_loop_signed_area(lp))
                            .sum();
                        let mut best: Option<(f64, f64)> = None; // (span, shift)
                        for dm in [-1.0, 0.0, 1.0] {
                            let m = m_near + dm;
                            let dv = m * tau;
                            let mut cand_lp = ChartLoop {
                                coords: out[k].coords.iter().map(|c| [c[0], c[1] + dv]).collect(),
                                delta_theta: out[k].delta_theta,
                                seg_to_edge: Vec::new(),
                            };
                            let (lo_k, hi_k) = v_bounds(&cand_lp);
                            let span = v0_hi.max(hi_k) - v0_lo.min(lo_k);
                            let sa = base_sa + torus_loop_signed_area(&cand_lp);
                            if span <= tau + POLOIDAL_SPAN_SLACK
                                && sa * target_sign > 0.0
                                && sa.abs() <= full_area * (1.0 + POLOIDAL_SPAN_SLACK)
                                && best.is_none_or(|(bs, _)| span < bs)
                            {
                                best = Some((span, dv));
                            }
                            let _ = &mut cand_lp;
                        }
                        let chosen_dv = best.map_or(m_near * tau, |(_, dv)| dv);
                        shift_loop_v(&mut out[k], chosen_dv);
                    }
                }
            }
        }
        Some(out)
    }

    fn measure_with_strips<'a>(
        &self,
        pts: &[[f64; 3]],
        face: &ResultFace,
        loops: &[ChartLoop],
        loop_strips: &[Vec<Option<EdgeStrip<'a>>>],
        ref_pt: [f64; 3],
        scale_ref: f64,
    ) -> ChartMeasure {
        let face_pts: Vec<[f64; 3]> = face
            .outer
            .iter()
            .chain(face.holes.iter().flatten())
            .filter_map(|&vi| pts.get(vi).copied())
            .collect();
        let face_span = centroid_diameter(face_pts.iter())
            .filter(|s| *s > 0.0)
            .unwrap_or_else(|| local_span(&face_pts))
            .max(scale_ref * 1.0e-3) // H-3: dimensionless fallback span scale
            .max(MIN_EXTENT);

        let o = sub(self.origin, ref_pt);
        if let ChartKind::Cylinder { radius } = self.kind {
            let all_straight = loop_strips.iter().all(|seg_strips| {
                seg_strips.iter().all(|opt| {
                    opt.as_ref()
                        .is_none_or(|st| matches!(st, EdgeStrip::Chart { .. }))
                })
            });
            if all_straight {
                let c1 = dot(o, self.e1);
                let c2 = dot(o, self.e2);
                let mut flux_o = 0.0;
                let mut signed_area = 0.0;
                const SINC_TAYLOR_LIM: f64 = 1.0e-4; // H-3: dimensionless sinc Taylor cutoff
                for cl in loops {
                    let sc = cl.coords.len();
                    for s in 0..sc {
                        let a = cl.coords[s];
                        let b = cl.seg_end(s);
                        let dt = b[0] - a[0];
                        let dx = b[1] - a[1];
                        let mid = 0.5 * (a[0] + b[0]);
                        let half = 0.5 * dt;
                        let sinc = if half.abs() < SINC_TAYLOR_LIM {
                            let h2 = half * half;
                            1.0 - h2 / 6.0 + h2 * h2 / 120.0
                        } else {
                            half.sin() / half
                        };
                        flux_o += radius * dx * sinc * (c1 * mid.sin() - c2 * mid.cos());
                        signed_area += -0.5 * dt * (a[1] + b[1]);
                    }
                }
                return ChartMeasure {
                    flux: radius * radius * signed_area + flux_o,
                    area: radius * signed_area.abs(),
                };
            }
        }
        let (mut flux, mut signed_area) = (0.0, 0.0);
        let cyl_x_mid = if matches!(self.kind, ChartKind::Cylinder { .. }) {
            let mut sum_x = 0.0;
            let mut count_x = 0usize;
            for cl in loops {
                for c in &cl.coords {
                    sum_x += c[1];
                    count_x += 1;
                }
            }
            if count_x > 0 {
                sum_x / count_x as f64
            } else {
                0.0
            }
        } else {
            0.0
        };
        let o_norm = norm(o);

        for (cl, seg_strips) in loops.iter().zip(loop_strips) {
            let sc = cl.coords.len();
            for s in 0..sc {
                let a = cl.coords[s];
                let b = cl.seg_end(s);
                if cl.seg_to_edge[s].is_none() {
                    // Blown-up x = 0 cone apex segment has zero area/flux contribution.
                    continue;
                }
                let strip_opt = seg_strips.get(s).and_then(|o_s| o_s.as_ref());
                let is_straight_chart =
                    strip_opt.is_none_or(|st| matches!(st, EdgeStrip::Chart { .. }));
                if is_straight_chart && a[0] == b[0] {
                    continue;
                }
                let max_c = max_abs_coord(&face_pts).max(o_norm);
                let (flux_ulp_scale, area_ulp_scale) = match self.kind {
                    ChartKind::Cylinder { radius } => (
                        max_c * face_span.max(radius) + radius * (radius + o_norm),
                        max_c.max(radius),
                    ),
                    _ => (max_c * face_span, max_c),
                };
                let abs_tol_f =
                    (1.0e-13 * face_span * face_span * face_span) // H-3: dimensionless quadrature floor
                        .max(32.0 * f64::EPSILON * flux_ulp_scale * face_span);
                let abs_tol_a =
                    (1.0e-13 * face_span * face_span) // H-3: dimensionless quadrature floor
                        .max(32.0 * f64::EPSILON * area_ulp_scale * face_span);
                let ts = match strip_opt {
                    Some(EdgeStrip::SurfacePairCurve {
                        surf0,
                        q0_a,
                        q0_b,
                        surf1,
                        q1_a,
                        q1_b,
                        pa,
                        pb,
                        scale_ref,
                        use_first,
                    }) => {
                        let other_net = match if *use_first { surf1 } else { surf0 } {
                            SurfaceEval::Net(net) => Some(*net),
                            SurfaceEval::Chart(_) => None,
                        };
                        if let Some(net) = other_net {
                            let all_knots = net_interior_knot_axes(net);
                            let (ep0, ep1) = if *use_first {
                                (*q1_a, *q1_b)
                            } else {
                                (*q0_a, *q0_b)
                            };
                            split_t_at_net_knots(&all_knots, ep0, ep1, &mut |t| {
                                let (q0, _, q1, _, _, _) = solve_surface_surface_newton(
                                    *surf0, *q0_a, *q0_b, *surf1, *q1_a, *q1_b, *pa, *pb,
                                    *scale_ref, t, *use_first,
                                );
                                if *use_first {
                                    q1
                                } else {
                                    q0
                                }
                            })
                        } else {
                            vec![0.0, 1.0]
                        }
                    }
                    Some(EdgeStrip::SameSurfaceChartCurve {
                        seam_net: Some((seam_net, ua, ub)),
                        ..
                    }) => {
                        let all_knots = net_interior_knot_axes(seam_net);
                        linear_net_knot_ts(&all_knots, *ua, *ub)
                    }
                    _ => vec![0.0, 1.0],
                };
                let chart_depth = if matches!(strip_opt, Some(EdgeStrip::SurfacePairCurve { .. })) {
                    MAX_ADAPT_DEPTH_CHART_PAIR
                } else {
                    MAX_ADAPT_DEPTH
                };
                for w in ts.windows(2) {
                    let (lo, hi) = (w[0], w[1]);
                    if !(hi > lo) {
                        continue;
                    }
                    let (seg_f, seg_a) =
                        gk15_adapt_pair(lo, hi, abs_tol_f, abs_tol_a, 0, chart_depth, &mut |t| {
                            let (q, dq_dt) = match strip_opt {
                                Some(st) if !matches!(st, EdgeStrip::Chart { .. }) => {
                                    st.eval_chart_d(t)
                                }
                                _ => (
                                    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
                                    [b[0] - a[0], b[1] - a[1]],
                                ),
                            };
                            if dq_dt[0] == 0.0 {
                                return (0.0, 0.0);
                            }
                            let q_eval = [q[0], q[1] - cyl_x_mid];
                            let (gf, ga) = self.green_primitives(q_eval, o);
                            (-gf * dq_dt[0], -ga * dq_dt[0])
                        });
                    flux += seg_f;
                    signed_area += seg_a;
                }
            }
            if let ChartKind::Cylinder { radius } = self.kind {
                if cyl_x_mid != 0.0 && cl.delta_theta != 0.0 && !cl.coords.is_empty() {
                    let c1 = dot(o, self.e1);
                    let c2 = dot(o, self.e2);
                    let t0 = cl.coords[0][0];
                    let t1 = t0 + cl.delta_theta;
                    let o_rho_int = c1 * (t1.sin() - t0.sin()) - c2 * (t1.cos() - t0.cos());
                    signed_area += -radius * cyl_x_mid * cl.delta_theta;
                    flux += -radius * cyl_x_mid * (radius * cl.delta_theta + o_rho_int);
                }
            }
        }

        if let ChartKind::Sphere {
            radius,
            outward_radial,
        } = self.kind
        {
            let tau = std::f64::consts::TAU;
            let total_w_turns: i32 = loops
                .iter()
                .map(|cl| (cl.delta_theta / tau).round() as i32)
                .sum();
            let s_int: i32 = if outward_radial { 1 } else { -1 };
            let s_flt = f64::from(s_int);
            let (has_north, has_south) = match s_int * total_w_turns {
                1 => (true, false),
                -1 => (false, true),
                0 => {
                    if s_flt * signed_area < 0.0 {
                        (true, true)
                    } else {
                        (false, false)
                    }
                }
                _ => (false, false),
            };
            let ca = dot(o, self.axis);
            let r2 = radius * radius;
            let r3 = r2 * radius;
            if has_north {
                flux += s_flt * tau * (r3 + 0.5 * r2 * ca);
                signed_area += s_flt * tau * r2;
            }
            if has_south {
                flux += s_flt * tau * (r3 - 0.5 * r2 * ca);
                signed_area += s_flt * tau * r2;
            }
        }

        ChartMeasure {
            flux,
            area: signed_area.abs(),
        }
    }
}

/// 15-point Gauss-Kronrod `(G7, K15)` abscissas on `[0, 1]` (symmetric around `0`).
const GK15_X: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];

const GK15_W: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];

const G7_W: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

const MAX_ADAPT_DEPTH: usize = 12;
const MAX_ADAPT_DEPTH_CHART_PAIR: usize = 8;
const MAX_ADAPT_DEPTH_OUTER: usize = 6;
const MAX_ADAPT_DEPTH_INNER: usize = 6;
const MAX_ADAPT_DEPTH_STRIP: usize = 12;
const ADAPT_REL_TOL: f64 = 1.0e-12; // H-3: dimensionless adaptive quadrature relative tolerance

fn gk15_adapt_pair(
    lo: f64,
    hi: f64,
    abs_tol_0: f64,
    abs_tol_1: f64,
    depth: usize,
    max_depth: usize,
    integrand: &mut impl FnMut(f64) -> (f64, f64),
) -> (f64, f64) {
    let half = 0.5 * (hi - lo);
    if !(half > 0.0) || !half.is_finite() {
        return (0.0, 0.0);
    }
    let mid = 0.5 * (lo + hi);
    let (fc0, fc1) = integrand(mid);
    let mut k0 = GK15_W[7] * fc0;
    let mut k1 = GK15_W[7] * fc1;
    let mut g0 = G7_W[3] * fc0;
    let mut g1 = G7_W[3] * fc1;
    for j in 0..7 {
        let dx = half * GK15_X[j];
        let (fm0, fm1) = integrand(mid - dx);
        let (fp0, fp1) = integrand(mid + dx);
        let s0 = fm0 + fp0;
        let s1 = fm1 + fp1;
        k0 += GK15_W[j] * s0;
        k1 += GK15_W[j] * s1;
        if j % 2 == 1 {
            let gw = G7_W[j / 2];
            g0 += gw * s0;
            g1 += gw * s1;
        }
    }
    k0 *= half;
    k1 *= half;
    g0 *= half;
    g1 *= half;
    let err0 = (k0 - g0).abs();
    let err1 = (k1 - g1).abs();
    let tol0 = (ADAPT_REL_TOL * k0.abs()).max(abs_tol_0);
    let tol1 = (ADAPT_REL_TOL * k1.abs()).max(abs_tol_1);
    if depth >= max_depth || mid == lo || mid == hi || (err0 <= tol0 && err1 <= tol1) {
        (k0, k1)
    } else {
        let l = gk15_adapt_pair(
            lo,
            mid,
            0.5 * abs_tol_0,
            0.5 * abs_tol_1,
            depth + 1,
            max_depth,
            integrand,
        );
        let r = gk15_adapt_pair(
            mid,
            hi,
            0.5 * abs_tol_0,
            0.5 * abs_tol_1,
            depth + 1,
            max_depth,
            integrand,
        );
        (l.0 + r.0, l.1 + r.1)
    }
}

/// Flux of the ruled strip between `img0(t)` (forward) and `img1(1 - t)` (reversed),
/// scaled by 3 (matches `total_flux` before `/ 3.0`).
fn strip_flux(
    img0: &EdgeStrip<'_>,
    img1: &EdgeStrip<'_>,
    same_smooth: bool,
    ref_pt: [f64; 3],
    scale_ref: f64,
    max_c: f64,
) -> f64 {
    if let (
        EdgeStrip::SameSurfaceChartCurve { pa, pb, .. },
        EdgeStrip::SameSurfaceChartCurve { .. },
    ) = (img0, img1)
    {
        let skip = if same_smooth {
            true
        } else {
            let chord_len = norm(sub(*pb, *pa));
            let coord_ulp = 16.0 * f64::EPSILON * max_abs_coord(&[*pa, *pb]);
            let mid_tol = (1.0e-12 * chord_len).max(32.0 * coord_ulp); // H-3: dimensionless midpoint agreement ratio
            let p0 = img0.eval_d(0.5).0;
            let p1 = img1.eval_d(0.5).0;
            norm(sub(p0, p1)) <= mid_tol
        };
        if skip {
            return 0.0;
        }
    }
    let s = scale_ref.max(MIN_EXTENT);
    let abs_tol = (1.0e-12 * s * s * s).max(32.0 * f64::EPSILON * max_c * s * s); // H-3: dimensionless quadrature floor scaled by scale_ref^3
    gk15_adapt_pair(0.0, 1.0, abs_tol, 0.0, 0, MAX_ADAPT_DEPTH_STRIP, &mut |t| {
        let (p, dp) = img0.eval_d(t);
        let (q, dq_rev) = img1.eval_d(1.0 - t);
        let dq = scale(dq_rev, -1.0);
        let d = sub(q, p);
        let dd = sub(dq, dp);
        let ps = sub(p, ref_pt);
        (-(det3(ps, dp, d) + 0.5 * det3(ps, dd, d)), 0.0)
    })
    .0
}

/// Signed Green's-theorem lune area between a planar face's straight chord
/// `a -> b` and its opposing curved half-edge `curved` (parameterized `b -> a`).
fn planar_lune_area(
    a: [f64; 3],
    curved: &EdgeStrip<'_>,
    n_plane: [f64; 3],
    scale_ref: f64,
    max_c: f64,
) -> f64 {
    let s = scale_ref.max(MIN_EXTENT);
    let abs_tol = (1.0e-13 * s * s).max(32.0 * f64::EPSILON * max_c * s); // H-3: dimensionless quadrature floor scaled by scale_ref^2
    0.5 * gk15_adapt_pair(0.0, 1.0, abs_tol, 0.0, 0, MAX_ADAPT_DEPTH, &mut |t| {
        let (c, dc_rev) = curved.eval_d(1.0 - t);
        let dc = scale(dc_rev, -1.0);
        (dot(cross(sub(c, a), dc), n_plane), 0.0)
    })
    .0
}

/// The chart loops of `holes` on `net`, whose loop is the face's outer
/// loop: `Some(vec![])` for a face without holes, `None` when a hole vertex
/// is off the net or a hole does not run against the outer loop in the
/// chart (its integral would then add material instead of removing it).
fn hole_loops_on_net(
    vertices: &[[f64; 3]],
    holes: &[Vec<usize>],
    net: &RationalNet,
) -> Option<Vec<Vec<[f64; 2]>>> {
    if holes.is_empty() {
        return Some(Vec::new());
    }
    let outer_sense = shoelace(&net.trim_uv()).signum();
    if outer_sense == 0.0 {
        return None;
    }
    holes
        .iter()
        .map(|hole| {
            let uvs = loop_uv_on_net(vertices, hole, net)?;
            let sense = shoelace(&uvs).signum();
            (uvs.len() >= 3 && sense != 0.0 && sense == -outer_sense).then_some(uvs)
        })
        .collect()
}

fn shoelace(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|k| poly[k][0] * poly[(k + 1) % n][1] - poly[(k + 1) % n][0] * poly[k][1])
        .sum::<f64>()
        / 2.0
}

fn integrate_rational_net_face(net: &RationalNet, ref_pt: [f64; 3]) -> (f64, f64) {
    let mut poly: Vec<[f64; 2]> = Vec::with_capacity(net.loop_uv().len() + 1);
    for (k, &uv) in net.loop_uv().iter().enumerate() {
        poly.push(uv);
        if let Some((at, depart)) = net.pole() {
            if k == at {
                poly.push(depart);
            }
        }
    }
    if poly.len() < 3 {
        return (0.0, 0.0);
    }
    if !super::diag::on("LOOK_NET_FLUX_TRIANGLES") {
        let (f, a) = integrate_net_boundary(net, &poly, ref_pt);
        return (f, a.abs());
    }
    let tris = triangulate_2d_polygon(&poly);
    let mut flux = 0.0;
    let mut area = 0.0;
    for [i, j, k] in tris {
        let (f, a) = integrate_net_tri(net, poly[i], poly[j], poly[k], 0, ref_pt);
        flux += f;
        area += a;
    }
    (flux, area)
}

/// The distinct knots of a knot vector strictly inside its domain.
fn interior_knots(knots: &[f64]) -> Vec<f64> {
    let (Some(&lo), Some(&hi)) = (knots.first(), knots.last()) else {
        return Vec::new();
    };
    let mut out: Vec<f64> = knots
        .iter()
        .copied()
        .filter(|&k| k > lo && k < hi)
        .collect();
    out.dedup();
    out
}

fn integrate_net_boundary(net: &RationalNet, poly: &[[f64; 2]], ref_pt: [f64; 3]) -> (f64, f64) {
    let n = poly.len();
    let strips: Vec<EdgeStrip<'_>> = (0..n)
        .map(|i| EdgeStrip::NetEdge {
            net,
            ua: poly[i],
            ub: poly[(i + 1) % n],
        })
        .collect();
    let refs: Vec<&EdgeStrip<'_>> = strips.iter().collect();
    let (f, a) = integrate_net_boundary_strips(net, &refs, ref_pt);
    (f, a.abs())
}

fn net_interior_knot_axes(net: &RationalNet) -> Vec<(usize, f64)> {
    let mut out: Vec<(usize, f64)> = interior_knots(net.knots_u())
        .into_iter()
        .map(|k| (0, k))
        .collect();
    out.extend(interior_knots(net.knots_v()).into_iter().map(|k| (1, k)));
    out
}

fn linear_net_knot_ts(all_knots: &[(usize, f64)], ua: [f64; 2], ub: [f64; 2]) -> Vec<f64> {
    let mut ts = vec![0.0, 1.0];
    if all_knots.is_empty() {
        return ts;
    }
    for &(axis, k) in all_knots {
        let (a, b) = (ua[axis], ub[axis]);
        if (a - k) * (b - k) < 0.0 {
            ts.push((k - a) / (b - a));
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    ts
}

fn split_t_at_net_knots(
    all_knots: &[(usize, f64)],
    q0_ep: [f64; 2],
    q1_ep: [f64; 2],
    eval_uv: &mut impl FnMut(f64) -> [f64; 2],
) -> Vec<f64> {
    let mut ts = vec![0.0, 1.0];
    if all_knots.is_empty() {
        return ts;
    }
    const KNOT_BRACKET_PAD: f64 = 1.0e-3; // H-3: dimensionless knot-crossing bracket pad
    let may_cross = all_knots.iter().any(|&(axis, k)| {
        let lo = q0_ep[axis].min(q1_ep[axis]);
        let hi = q0_ep[axis].max(q1_ep[axis]);
        let pad = 0.5 * (hi - lo) + KNOT_BRACKET_PAD;
        k >= lo - pad && k <= hi + pad
    });
    if may_cross {
        const SAMPLES: usize = 32;
        let mut qs = Vec::with_capacity(SAMPLES + 1);
        qs.push(q0_ep);
        for s in 1..SAMPLES {
            let t = s as f64 / SAMPLES as f64;
            qs.push(eval_uv(t));
        }
        qs.push(q1_ep);
        for &(axis, k) in all_knots {
            for s in 0..SAMPLES {
                let fa = qs[s][axis] - k;
                let fb = qs[s + 1][axis] - k;
                if fa * fb < 0.0 {
                    let mut lo_t = s as f64 / SAMPLES as f64;
                    let mut hi_t = (s + 1) as f64 / SAMPLES as f64;
                    let mut f_lo = fa;
                    for _ in 0..12 {
                        let mid_t = 0.5 * (lo_t + hi_t);
                        let f_mid = eval_uv(mid_t)[axis] - k;
                        if f_lo * f_mid <= 0.0 {
                            hi_t = mid_t;
                        } else {
                            lo_t = mid_t;
                            f_lo = f_mid;
                        }
                    }
                    ts.push(0.5 * (lo_t + hi_t));
                }
            }
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    ts
}

/// Signed `(flux_x3, signed_area)` of a net over boundary strips `strips` by
/// Green's theorem using adaptive `(G7, K15)` quadrature split at knot lines.
fn integrate_net_boundary_strips(
    net: &RationalNet,
    strips: &[&EdgeStrip<'_>],
    ref_pt: [f64; 3],
) -> (f64, f64) {
    let (ku, kv) = (interior_knots(net.knots_u()), interior_knots(net.knots_v()));
    // `inner` is the chart axis integrated first.
    let inner = usize::from(kv.len() < ku.len());
    let outer = 1 - inner;
    let inner_knots = if inner == 0 { &ku } else { &kv };
    let inner_start = if inner == 0 {
        net.knots_u().first()
    } else {
        net.knots_v().first()
    }
    .copied()
    .unwrap_or(0.0);
    let at = |a: f64, b: f64| if inner == 0 { [a, b] } else { [b, a] };
    // Green: with inner = u, the integral is the loop integral of F dv; with
    // inner = v it is minus the loop integral of G du.
    let sense = if inner == 0 { 1.0 } else { -1.0 };
    let (patch_span_raw, patch_arith) = net_span_and_arith(net);
    let patch_span = patch_span_raw.max(MIN_EXTENT);
    let abs_tol_f = (1.0e-13 * patch_span * patch_span * patch_span) // H-3: dimensionless quadrature floor scaled by span^3
        .max(64.0 * patch_arith * patch_span * patch_span);
    let abs_tol_a = (1.0e-13 * patch_span * patch_span) // H-3: dimensionless quadrature floor scaled by span^2
        .max(64.0 * patch_arith * patch_span);

    let (pu, pv) = net.degrees();
    let ku_all = net.knots_u();
    let kv_all = net.knots_v();
    let fast_dims = if pu <= MAX_LOCAL_BSPLINE_DEG && pv <= MAX_LOCAL_BSPLINE_DEG {
        match (
            ku_all.len().checked_sub(pu + 1),
            kv_all.len().checked_sub(pv + 1),
        ) {
            (Some(cu), Some(cv)) if cu > pu && cv > pv => Some((cu, cv)),
            _ => None,
        }
    } else {
        None
    };

    let (p_in, p_out, knots_in, knots_out, c_in, c_out, cu_stride) = match fast_dims {
        Some((cu, cv)) if inner == 0 => (pu, pv, ku_all, kv_all, cu, cv, cu),
        Some((cu, cv)) => (pv, pu, kv_all, ku_all, cv, cu, cu),
        None => (0, 0, &[][..], &[][..], 0, 0, 0),
    };
    let fast_ok = fast_dims.is_some();
    let (inner_lo, inner_hi) = if fast_ok {
        (knots_in[p_in], knots_in[c_in])
    } else {
        (inner_start, inner_start)
    };
    let (outer_lo, outer_hi) = if fast_ok {
        (knots_out[p_out], knots_out[c_out])
    } else {
        (0.0, 0.0)
    };
    let mut inner_span_table: Vec<(f64, f64, usize)> = Vec::new();
    if fast_ok {
        let mut prev = inner_start;
        for &k in inner_knots {
            if k > prev {
                let mid = (0.5 * (prev + k)).clamp(inner_lo, inner_hi);
                let span_i = find_bspline_span(knots_in, p_in, c_in, mid);
                inner_span_table.push((prev, k, span_i));
                prev = k;
            }
        }
    }
    let mut row_buf: Vec<[f64; 8]> = if fast_ok {
        vec![[0.0; 8]; c_in]
    } else {
        Vec::new()
    };
    let pts = net.points();
    let wts = net.weights();

    let mut primitive = |x: f64, y: f64| -> (f64, f64) {
        if !(x > inner_start) {
            return (0.0, 0.0);
        }
        if !fast_ok {
            let (mut f, mut a) = (0.0, 0.0);
            let mut prev = inner_start;
            for &k in inner_knots {
                if !(k < x) {
                    break;
                }
                if k > prev {
                    let (sf, sa) = gk15_adapt_pair(
                        prev,
                        k,
                        abs_tol_f,
                        abs_tol_a,
                        0,
                        MAX_ADAPT_DEPTH_INNER,
                        &mut |s| {
                            let uv = at(s, y);
                            eval_net_flux_area(net, uv[0], uv[1], ref_pt)
                        },
                    );
                    f += sf;
                    a += sa;
                    prev = k;
                }
            }
            if x > prev {
                let (sf, sa) = gk15_adapt_pair(
                    prev,
                    x,
                    abs_tol_f,
                    abs_tol_a,
                    0,
                    MAX_ADAPT_DEPTH_INNER,
                    &mut |s| {
                        let uv = at(s, y);
                        eval_net_flux_area(net, uv[0], uv[1], ref_pt)
                    },
                );
                f += sf;
                a += sa;
            }
            return (f, a);
        }

        // Exact outer-basis slice: hold `y` constant across all inner quadrature
        // points so Cox-de Boor in the outer direction runs once per `y`, and
        // inner evaluation reduces to a single 1D local span contraction.
        let yc = y.clamp(outer_lo, outer_hi);
        let span_out = find_bspline_span(knots_out, p_out, c_out, yc);
        let mut b_out = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
        let mut db_out = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
        bspline_basis_and_deriv_at_span(knots_out, p_out, span_out, yc, &mut b_out, &mut db_out);

        let full_count = inner_span_table.partition_point(|&(_, k, _)| k < x);
        let prev_after_full = if full_count > 0 {
            inner_span_table[full_count - 1].1
        } else {
            inner_start
        };
        let tail_split = prev_after_full < inner_hi && x > inner_hi;
        let tail_span = if x > prev_after_full {
            if tail_split {
                c_in - 1
            } else {
                let mid = (0.5 * (prev_after_full + x)).clamp(inner_lo, inner_hi);
                find_bspline_span(knots_in, p_in, c_in, mid)
            }
        } else if full_count > 0 {
            inner_span_table[full_count - 1].2
        } else {
            p_in
        };
        let max_span_i = tail_span.min(c_in - 1);
        let base_j = span_out - p_out;
        for i in 0..=max_span_i {
            let mut r = [0.0_f64; 8];
            for rj in 0..=p_out {
                let j = base_j + rj;
                let idx = if inner == 0 {
                    i + cu_stride * j
                } else {
                    j + cu_stride * i
                };
                let wt = wts[idx];
                let p = pts[idx];
                let b = b_out[rj] * wt;
                let db = db_out[rj] * wt;
                r[0] += b * p[0];
                r[1] += b * p[1];
                r[2] += b * p[2];
                r[3] += b;
                r[4] += db * p[0];
                r[5] += db * p[1];
                r[6] += db * p[2];
                r[7] += db;
            }
            row_buf[i] = r;
        }

        let eval_span = |s: f64, span_i: usize| -> (f64, f64) {
            let sc = s.clamp(inner_lo, inner_hi);
            let mut bi = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
            let mut dbi = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
            bspline_basis_and_deriv_at_span(knots_in, p_in, span_i, sc, &mut bi, &mut dbi);
            let base_i = span_i - p_in;
            let (mut ax, mut ay, mut az, mut aw) = (0.0, 0.0, 0.0, 0.0);
            let (mut asx, mut asy, mut asz, mut asw) = (0.0, 0.0, 0.0, 0.0);
            let (mut ayx, mut ayy, mut ayz, mut ayw) = (0.0, 0.0, 0.0, 0.0);
            for ri in 0..=p_in {
                let row = row_buf[base_i + ri];
                let b = bi[ri];
                let db = dbi[ri];
                ax += b * row[0];
                ay += b * row[1];
                az += b * row[2];
                aw += b * row[3];
                asx += db * row[0];
                asy += db * row[1];
                asz += db * row[2];
                asw += db * row[3];
                ayx += b * row[4];
                ayy += b * row[5];
                ayz += b * row[6];
                ayw += b * row[7];
            }
            if !(aw.abs() > 0.0 && aw.is_finite()) {
                return (0.0, 0.0);
            }
            let inv = 1.0 / aw;
            let pt = [ax * inv, ay * inv, az * inv];
            let ds = [
                (asx - asw * pt[0]) * inv,
                (asy - asw * pt[1]) * inv,
                (asz - asw * pt[2]) * inv,
            ];
            let dy = [
                (ayx - ayw * pt[0]) * inv,
                (ayy - ayw * pt[1]) * inv,
                (ayz - ayw * pt[2]) * inv,
            ];
            let n = if inner == 0 {
                cross(ds, dy)
            } else {
                cross(dy, ds)
            };
            (dot(sub(pt, ref_pt), n), norm(n))
        };

        let (mut f, mut a) = (0.0, 0.0);
        for &(lo, hi, span_i) in &inner_span_table[..full_count] {
            let (sf, sa) = gk15_adapt_pair(
                lo,
                hi,
                abs_tol_f,
                abs_tol_a,
                0,
                MAX_ADAPT_DEPTH_INNER,
                &mut |s| eval_span(s, span_i),
            );
            f += sf;
            a += sa;
        }
        if x > prev_after_full {
            if tail_split {
                let mid = (0.5 * (prev_after_full + inner_hi)).clamp(inner_lo, inner_hi);
                let span_pre = find_bspline_span(knots_in, p_in, c_in, mid);
                let (sf1, sa1) = gk15_adapt_pair(
                    prev_after_full,
                    inner_hi,
                    abs_tol_f,
                    abs_tol_a,
                    0,
                    MAX_ADAPT_DEPTH_INNER,
                    &mut |s| eval_span(s, span_pre),
                );
                let (sf2, sa2) = gk15_adapt_pair(
                    inner_hi,
                    x,
                    abs_tol_f,
                    abs_tol_a,
                    0,
                    MAX_ADAPT_DEPTH_INNER,
                    &mut |s| eval_span(s, c_in - 1),
                );
                f += sf1 + sf2;
                a += sa1 + sa2;
            } else {
                let (sf, sa) = gk15_adapt_pair(
                    prev_after_full,
                    x,
                    abs_tol_f,
                    abs_tol_a,
                    0,
                    MAX_ADAPT_DEPTH_INNER,
                    &mut |s| eval_span(s, tail_span),
                );
                f += sf;
                a += sa;
            }
        }
        (f, a)
    };

    let mut all_knots: Vec<(usize, f64)> = ku.iter().map(|&k| (0, k)).collect();
    all_knots.extend(kv.iter().map(|&k| (1, k)));
    let (mut flux, mut area) = (0.0, 0.0);
    for strip in strips {
        if let EdgeStrip::NetEdge { ua, ub, .. } = strip {
            if ub[outer] == ua[outer] {
                continue;
            }
        }
        let ts = if all_knots.is_empty() {
            vec![0.0, 1.0]
        } else if let EdgeStrip::NetEdge { ua, ub, .. } = strip {
            linear_net_knot_ts(&all_knots, *ua, *ub)
        } else {
            let q0_ep = strip.eval_chart_d(0.0).0;
            let q1_ep = strip.eval_chart_d(1.0).0;
            split_t_at_net_knots(&all_knots, q0_ep, q1_ep, &mut |t| strip.eval_chart_d(t).0)
        };
        for w in ts.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            if !(hi > lo) {
                continue;
            }
            let (sf, sa) = gk15_adapt_pair(
                lo,
                hi,
                abs_tol_f,
                abs_tol_a,
                0,
                MAX_ADAPT_DEPTH_OUTER,
                &mut |t| {
                    let (q, dq_dt) = strip.eval_chart_d(t);
                    let d_out = dq_dt[outer];
                    if d_out == 0.0 {
                        return (0.0, 0.0);
                    }
                    let (f, a) = primitive(q[inner], q[outer]);
                    (f * d_out, a * d_out)
                },
            );
            flux += sf;
            area += sa;
        }
    }
    (sense * flux, sense * area)
}

const DUNAVANT7: [(f64, f64, f64); 7] = [
    (1.0 / 3.0, 1.0 / 3.0, 0.225),
    (
        0.059_715_871_789_769_8,
        0.470_142_064_105_115_1,
        0.132_394_152_788_506_2,
    ),
    (
        0.470_142_064_105_115_1,
        0.059_715_871_789_769_8,
        0.132_394_152_788_506_2,
    ),
    (
        0.470_142_064_105_115_1,
        0.470_142_064_105_115_1,
        0.132_394_152_788_506_2,
    ),
    (
        0.797_426_985_353_087_3,
        0.101_286_507_323_456_3,
        0.125_939_180_544_827_1,
    ),
    (
        0.101_286_507_323_456_3,
        0.797_426_985_353_087_3,
        0.125_939_180_544_827_1,
    ),
    (
        0.101_286_507_323_456_3,
        0.101_286_507_323_456_3,
        0.125_939_180_544_827_1,
    ),
];

const MAX_LOCAL_BSPLINE_DEG: usize = 15;

#[inline]
fn find_bspline_span(knots: &[f64], p: usize, count: usize, tc: f64) -> usize {
    p + knots[p + 1..count].partition_point(|&k| k <= tc)
}

fn bspline_basis_and_deriv_at_span(
    knots: &[f64],
    p: usize,
    span: usize,
    tc: f64,
    val: &mut [f64; MAX_LOCAL_BSPLINE_DEG + 1],
    deriv: &mut [f64; MAX_LOCAL_BSPLINE_DEG + 1],
) {
    if p == 0 {
        val[0] = 1.0;
        deriv[0] = 0.0;
        return;
    }
    let mut n_prev = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    let mut left = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    let mut right = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    val[0] = 1.0;
    if p == 1 {
        n_prev[0] = 1.0;
    }
    for j in 1..=p {
        left[j] = tc - knots[span + 1 - j];
        right[j] = knots[span + j] - tc;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom != 0.0 { val[r] / denom } else { 0.0 };
            val[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        val[j] = saved;
        if j + 1 == p {
            n_prev[..p].copy_from_slice(&val[..p]);
        }
    }
    let pf = p as f64;
    for r in 0..=p {
        let i = span - p + r;
        let prev_i = if r > 0 { n_prev[r - 1] } else { 0.0 };
        let prev_next = if r < p { n_prev[r] } else { 0.0 };
        let d1 = knots[i + p] - knots[i];
        let term1 = if d1.abs() > 0.0 { prev_i / d1 } else { 0.0 };
        let d2 = knots[i + p + 1] - knots[i + 1];
        let term2 = if d2.abs() > 0.0 { prev_next / d2 } else { 0.0 };
        deriv[r] = pf * (term1 - term2);
    }
}

/// Zero-allocation exact sparse Cox-de Boor rational jet evaluation matching
/// `RationalNet::eval_jet_uv`, visiting only the `(pu + 1) * (pv + 1)` active
/// control points in the current knot span.
fn eval_net_jet_uv_fast(net: &RationalNet, uv: [f64; 2]) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let (pu, pv) = net.degrees();
    if pu > MAX_LOCAL_BSPLINE_DEG || pv > MAX_LOCAL_BSPLINE_DEG {
        return net.eval_jet_uv(uv);
    }
    let ku = net.knots_u();
    let kv = net.knots_v();
    let cu = ku.len().checked_sub(pu + 1)?;
    let cv = kv.len().checked_sub(pv + 1)?;
    if cu <= pu || cv <= pv {
        return net.eval_jet_uv(uv);
    }
    let uc = uv[0].clamp(ku[pu], ku[cu]);
    let vc = uv[1].clamp(kv[pv], kv[cv]);
    let span_u = find_bspline_span(ku, pu, cu, uc);
    let span_v = find_bspline_span(kv, pv, cv, vc);
    let mut bu = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    let mut dbu = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    let mut bv = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    let mut dbv = [0.0_f64; MAX_LOCAL_BSPLINE_DEG + 1];
    bspline_basis_and_deriv_at_span(ku, pu, span_u, uc, &mut bu, &mut dbu);
    bspline_basis_and_deriv_at_span(kv, pv, span_v, vc, &mut bv, &mut dbv);

    let pts = net.points();
    let wts = net.weights();
    let base_u = span_u - pu;
    let base_v = span_v - pv;
    let (mut x, mut xu, mut xv) = ([0.0_f64; 3], [0.0_f64; 3], [0.0_f64; 3]);
    let (mut w, mut wu, mut wv) = (0.0_f64, 0.0_f64, 0.0_f64);
    for rj in 0..=pv {
        let j = base_v + rj;
        let bvj = bv[rj];
        let dbvj = dbv[rj];
        let row = cu * j + base_u;
        for ri in 0..=pu {
            let wt = wts[row + ri];
            let p = pts[row + ri];
            let bui = bu[ri];
            let dbui = dbu[ri];
            let b = bui * bvj * wt;
            let b_u = dbui * bvj * wt;
            let b_v = bui * dbvj * wt;
            x[0] += b * p[0];
            x[1] += b * p[1];
            x[2] += b * p[2];
            xu[0] += b_u * p[0];
            xu[1] += b_u * p[1];
            xu[2] += b_u * p[2];
            xv[0] += b_v * p[0];
            xv[1] += b_v * p[1];
            xv[2] += b_v * p[2];
            w += b;
            wu += b_u;
            wv += b_v;
        }
    }
    if !(w.abs() > 0.0 && w.is_finite()) {
        return None;
    }
    let inv = 1.0 / w;
    let pt = [x[0] * inv, x[1] * inv, x[2] * inv];
    let du = [
        (xu[0] - wu * pt[0]) * inv,
        (xu[1] - wu * pt[1]) * inv,
        (xu[2] - wu * pt[2]) * inv,
    ];
    let dv = [
        (xv[0] - wv * pt[0]) * inv,
        (xv[1] - wv * pt[1]) * inv,
        (xv[2] - wv * pt[2]) * inv,
    ];
    Some((pt, du, dv))
}

fn eval_net_flux_area(net: &RationalNet, u: f64, v: f64, ref_pt: [f64; 3]) -> (f64, f64) {
    let Some((p, du, dv)) = eval_net_jet_uv_fast(net, [u, v]) else {
        return (0.0, 0.0);
    };
    let n = cross(du, dv);
    (dot(sub(p, ref_pt), n), norm(n))
}

fn net_tri_rule(
    net: &RationalNet,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    ref_pt: [f64; 3],
) -> (f64, f64) {
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut sf = 0.0;
    let mut sa = 0.0;
    for (s, t, w) in DUNAVANT7 {
        let u = a[0] + s * (b[0] - a[0]) + t * (c[0] - a[0]);
        let v = a[1] + s * (b[1] - a[1]) + t * (c[1] - a[1]);
        let (f, ar) = eval_net_flux_area(net, u, v, ref_pt);
        sf += w * f;
        sa += w * ar;
    }
    (0.5 * det * sf, 0.5 * det.abs() * sa)
}

/// Refinement depth of the adaptive triangle quadrature; it only refines
/// where the coarse and fine rules disagree.
const NET_TRI_MAX_DEPTH: usize = 4;

fn integrate_net_tri(
    net: &RationalNet,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    depth: usize,
    ref_pt: [f64; 3],
) -> (f64, f64) {
    let coarse = net_tri_rule(net, a, b, c, ref_pt);
    if depth >= NET_TRI_MAX_DEPTH {
        return coarse;
    }
    let ab = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let bc = [0.5 * (b[0] + c[0]), 0.5 * (b[1] + c[1])];
    let ca = [0.5 * (c[0] + a[0]), 0.5 * (c[1] + a[1])];
    let s0 = net_tri_rule(net, a, ab, ca, ref_pt);
    let s1 = net_tri_rule(net, ab, b, bc, ref_pt);
    let s2 = net_tri_rule(net, ca, bc, c, ref_pt);
    let s3 = net_tri_rule(net, ab, bc, ca, ref_pt);
    let fine = (s0.0 + s1.0 + s2.0 + s3.0, s0.1 + s1.1 + s2.1 + s3.1);
    let tol_f = 1.0e-11 * fine.0.abs().max(fine.1.abs() * fine.1.abs().sqrt()); // H-3: dimensionless quadrature ratio
    let tol_a = 1.0e-11 * fine.1.abs(); // H-3: dimensionless quadrature ratio
    if (fine.0 - coarse.0).abs() <= tol_f && (fine.1 - coarse.1).abs() <= tol_a {
        return fine;
    }
    let r0 = integrate_net_tri(net, a, ab, ca, depth + 1, ref_pt);
    let r1 = integrate_net_tri(net, ab, b, bc, depth + 1, ref_pt);
    let r2 = integrate_net_tri(net, ca, bc, c, depth + 1, ref_pt);
    let r3 = integrate_net_tri(net, ab, bc, ca, depth + 1, ref_pt);
    (r0.0 + r1.0 + r2.0 + r3.0, r0.1 + r1.1 + r2.1 + r3.1)
}

/// Simple ear-clipping triangulation of a 2D polygon (for convex or concave UV loops).
fn triangulate_2d_polygon(pts: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    let area2: f64 = (0..n)
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    let ccw = area2 >= 0.0;
    let mut rem: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    while rem.len() > 3 && guard < n * n + 8 {
        guard += 1;
        let m = rem.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = rem[(i + m - 1) % m];
            let curr = rem[i];
            let next = rem[(i + 1) % m];
            let a = pts[prev];
            let b = pts[curr];
            let c = pts[next];
            let cross2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if (ccw && cross2 < -1.0e-14) || (!ccw && cross2 > 1.0e-14) {
                continue;
            }
            let mut inside = false;
            for &other in &rem {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_tri_2d(pts[other], a, b, c) {
                    inside = true;
                    break;
                }
            }
            if !inside {
                out.push([prev, curr, next]);
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if rem.len() == 3 {
        out.push([rem[0], rem[1], rem[2]]);
    } else if rem.len() > 3 {
        // Fallback fan if degenerate collinear points remain.
        for i in 1..(rem.len() - 1) {
            out.push([rem[0], rem[i], rem[i + 1]]);
        }
    }
    out
}

fn point_in_tri_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let s1 = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let s2 = (c[0] - b[0]) * (p[1] - b[1]) - (c[1] - b[1]) * (p[0] - b[0]);
    let s3 = (a[0] - c[0]) * (p[1] - c[1]) - (a[1] - c[1]) * (p[0] - c[0]);
    let has_neg = s1 < -1.0e-13 || s2 < -1.0e-13 || s3 < -1.0e-13;
    let has_pos = s1 > 1.0e-13 || s2 > 1.0e-13 || s3 > 1.0e-13;
    !(has_neg && has_pos)
}

fn compact_vertex(
    old_idx: usize,
    new_vertices: &[[f64; 3]],
    old_vertices: &[ResultVertex],
    prev_rev: u64,
    remap: &mut [usize],
    compact_pts: &mut Vec<[f64; 3]>,
    compact_vids: &mut Vec<VertexId>,
) -> Result<usize, Cause> {
    let pt = *new_vertices
        .get(old_idx)
        .ok_or_else(|| table_refusal("replacement face references out-of-range vertex"))?;
    if remap[old_idx] != usize::MAX {
        return Ok(remap[old_idx]);
    }
    let idx = compact_pts.len();
    remap[old_idx] = idx;
    compact_pts.push(pt);
    let vid = if let Some(ov) = old_vertices.get(old_idx) {
        if norm(sub(ov.point, pt)) <= 1.0e-12 {
            ov.id
        } else {
            VertexId(hash_vertex(prev_rev.wrapping_add(1), idx as u64, pt))
        }
    } else {
        VertexId(hash_vertex(prev_rev.wrapping_add(1), idx as u64, pt))
    };
    compact_vids.push(vid);
    Ok(idx)
}

fn face_input_carriers_and_net(
    vertices: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    carrier: &FaceCarrier,
) -> (
    Vec<CarrierClass>,
    Vec<Vec<CarrierClass>>,
    Option<RationalNet>,
    Vec<[f64; 2]>,
    Vec<Vec<[f64; 2]>>,
    Option<CarrierProjection>,
) {
    let carriers = assembled_carriers(outer.len());
    let hole_carriers: Vec<Vec<CarrierClass>> =
        holes.iter().map(|h| assembled_carriers(h.len())).collect();
    match carrier {
        FaceCarrier::Plane {
            origin,
            u_axis,
            v_axis,
            ..
        } => {
            let proj = Some(CarrierProjection::PlanarFrame {
                origin: *origin,
                e1: *u_axis,
                e2: *v_axis,
            });
            if outer.len() != 4 || !holes.is_empty() {
                if let Some((net, outer_uv, hole_uvs)) =
                    planar_polygon_net_with_holes(vertices, outer, holes, *origin, *u_axis, *v_axis)
                {
                    return (carriers, hole_carriers, Some(net), outer_uv, hole_uvs, proj);
                }
            }
            (carriers, hole_carriers, None, Vec::new(), Vec::new(), proj)
        }
        FaceCarrier::Cylinder { net, .. }
        | FaceCarrier::Cone { net, .. }
        | FaceCarrier::Sphere { net, .. }
        | FaceCarrier::Torus { net, .. } => {
            let out_net = net
                .as_ref()
                .filter(|n| holes.is_empty() && n.loop_uv().len() == outer.len())
                .cloned();
            (
                carriers,
                hole_carriers,
                out_net,
                Vec::new(),
                Vec::new(),
                None,
            )
        }
        FaceCarrier::Rational { net } => {
            let out_net =
                (holes.is_empty() && net.loop_uv().len() == outer.len()).then(|| net.clone());
            (
                carriers,
                hole_carriers,
                out_net,
                Vec::new(),
                Vec::new(),
                None,
            )
        }
        FaceCarrier::Faceted => (carriers, hole_carriers, None, Vec::new(), Vec::new(), None),
    }
}

/// Builds a planar degree-(1,1) [`RationalNet`] whose UV bounding rectangle encloses
/// `outer` (and any `holes`) in the plane `(origin, u_axis, v_axis)`, returning
/// `(net, outer_uv, hole_uvs)` so multi-vertex and holed planar faces re-enter R3 cleanly.
fn planar_polygon_net_with_holes(
    vertices: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    origin: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
) -> Option<(RationalNet, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>)> {
    if outer.len() < 3 {
        return None;
    }
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let mut proj_outer = Vec::with_capacity(outer.len());
    for &vi in outer {
        let p = *vertices.get(vi)?;
        let rel = sub(p, origin);
        let u = dot(rel, u_axis);
        let v = dot(rel, v_axis);
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
        proj_outer.push([u, v]);
    }
    let mut proj_holes = Vec::with_capacity(holes.len());
    for h in holes {
        let mut ph = Vec::with_capacity(h.len());
        for &vi in h {
            let p = *vertices.get(vi)?;
            let rel = sub(p, origin);
            let u = dot(rel, u_axis);
            let v = dot(rel, v_axis);
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
            ph.push([u, v]);
        }
        proj_holes.push(ph);
    }
    let du = u_max - u_min;
    let dv = v_max - v_min;
    if !(du > 1.0e-12 && dv > 1.0e-12) {
        return None;
    }
    let pt = |u: f64, v: f64| add(origin, add(scale(u_axis, u), scale(v_axis, v)));
    let points = vec![
        pt(u_min, v_min),
        pt(u_max, v_min),
        pt(u_min, v_max),
        pt(u_max, v_max),
    ];
    let weights = vec![1.0; 4];
    let knots = vec![0.0, 0.0, 1.0, 1.0];
    let norm_uv = |[u, v]: [f64; 2]| {
        [
            ((u - u_min) / du).clamp(0.0, 1.0),
            ((v - v_min) / dv).clamp(0.0, 1.0),
        ]
    };
    let loop_uv: Vec<[f64; 2]> = proj_outer.into_iter().map(norm_uv).collect();
    let hole_uvs: Vec<Vec<[f64; 2]>> = proj_holes
        .into_iter()
        .map(|ph| ph.into_iter().map(norm_uv).collect())
        .collect();
    let net =
        RationalNet::from_parts(1, 1, knots.clone(), knots, points, weights, loop_uv.clone())?;
    let outer_uv = if hole_uvs.is_empty() {
        Vec::new()
    } else {
        loop_uv
    };
    Some((net, outer_uv, hole_uvs))
}

/// Emits an exact rational quadratic O-grid (`m` outer circular wings + 1 inner
/// polygon) for a hole-free circular planar disk cap so its circular rim edges
/// agree with adjacent cylinder/cone/torus patches to machine precision (zero
/// chord sagitta on coplanar Boolean re-entry).
fn emit_planar_disk_ogrid(
    pts: &mut Vec<[f64; 3]>,
    outer: &[usize],
    carrier: &FaceCarrier,
    edges: &[ResultEdge],
    seg_circle_edge: &HashMap<(usize, usize), usize>,
    twin_face: &HashMap<(usize, usize), usize>,
    face_inputs: &mut Vec<LeafFaceInput>,
) -> bool {
    let FaceCarrier::Plane { origin, normal, .. } = *carrier else {
        return false;
    };
    let n = outer.len();
    if n < 4 {
        return false;
    }
    let Some(&ei) = seg_circle_edge.get(&(outer[0], outer[1])) else {
        return false;
    };
    let EdgeCarrier::Circle {
        center,
        radius,
        periodic: true,
        ..
    } = edges[ei].carrier
    else {
        return false;
    };
    if !(radius > MIN_EXTENT) {
        return false;
    }
    for k in 0..n {
        if seg_circle_edge.get(&(outer[k], outer[(k + 1) % n])) != Some(&ei) {
            return false;
        }
    }
    let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
    let r_tol = 1.0e-4 * radius + ArithmeticBound::of_coords(&[center]).as_f64(); // H-3: dimensionless radius ratio
    let mut ring: Vec<usize> = outer.to_vec();
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(n);
    let mut opps: Vec<Option<usize>> = Vec::with_capacity(n);
    for k in 0..n {
        let Some(&p) = pts.get(ring[k]) else {
            return false;
        };
        let rel = sub(p, c_plane);
        let rad = sub(rel, scale(normal, dot(rel, normal)));
        let r = norm(rad);
        if (r - radius).abs() > r_tol {
            return false;
        }
        let Some(rh) = normalize(rad) else {
            return false;
        };
        rad_hats.push(rh);
        opps.push(twin_face.get(&(ring[(k + 1) % n], ring[k])).copied());
    }
    if dot(cross(rad_hats[0], rad_hats[1]), normal) <= 0.0 {
        return false;
    }

    if let Some(first_seam) = (0..n).find(|&k| opps[k] != opps[(k + n - 1) % n]) {
        ring.rotate_left(first_seam);
        rad_hats.rotate_left(first_seam);
        opps.rotate_left(first_seam);
    }

    let mut seam_bounds: Vec<usize> = vec![0];
    for k in 1..n {
        if opps[k] != opps[k - 1] {
            seam_bounds.push(k);
        }
    }
    seam_bounds.push(n);

    let sweep_ccw = |i_a: usize, i_b: usize| -> f64 {
        let mut total = 0.0;
        for k in i_a..i_b {
            let r0 = rad_hats[k % n];
            let r1 = rad_hats[(k + 1) % n];
            let c = dot(r0, r1).clamp(-1.0, 1.0);
            let s = dot(cross(r0, r1), normal);
            let mut a = s.atan2(c);
            if a <= 0.0 {
                a += std::f64::consts::TAU;
            }
            total += a;
        }
        total
    };

    let mut chunk_bounds: Vec<usize> = vec![0];
    for w in seam_bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let turn = sweep_ccw(a, b);
        let parts = ((turn / (std::f64::consts::FRAC_PI_2 + 0.02)).ceil() as usize).max(1);
        let span = b - a;
        for p in 1..=parts {
            let idx = a + (p * span) / parts;
            if idx > *chunk_bounds.last().unwrap_or(&0) {
                chunk_bounds.push(idx);
            }
        }
    }
    if chunk_bounds.len() < 4 {
        chunk_bounds = (0..=4).map(|c| (c * n) / 4).collect();
    }
    let m = chunk_bounds.len() - 1;
    if m < 3 {
        return false;
    }

    let base_pt_len = pts.len();
    let mut inner_pts: Vec<[f64; 3]> = Vec::with_capacity(m);
    let mut inner_ids: Vec<usize> = Vec::with_capacity(m);
    for c in 0..m {
        let rh = rad_hats[chunk_bounds[c] % n];
        inner_ids.push(base_pt_len + c);
        inner_pts.push(add(c_plane, scale(rh, 0.5 * radius)));
    }

    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    let mut staged: Vec<LeafFaceInput> = Vec::with_capacity(m + 1);
    for c in 0..m {
        let i_start = chunk_bounds[c];
        let i_end = chunk_bounds[c + 1];
        if i_end <= i_start {
            return false;
        }
        let turn = sweep_ccw(i_start, i_end);
        if !(turn > 1.0e-6 && turn < std::f64::consts::PI - 1.0e-3) {
            return false;
        }
        let wu = (0.5 * turn).cos();
        let r_a = rad_hats[i_start % n];
        let r_b = rad_hats[i_end % n];
        let Some(r_mid) = normalize(add(r_a, r_b)) else {
            return false;
        };
        let p0_0 = pts[ring[i_start % n]];
        let p0_1 = add(c_plane, scale(r_mid, radius / wu));
        let p0_2 = pts[ring[i_end % n]];
        let q0 = inner_pts[c];
        let q2 = inner_pts[(c + 1) % m];
        let q1 = scale(add(q0, q2), 0.5);

        let segs = i_end - i_start;
        let mut loop_ = Vec::with_capacity(segs + 3);
        let mut carriers = Vec::with_capacity(segs + 3);
        let mut loop_uv = Vec::with_capacity(segs + 3);
        for k in i_start..=i_end {
            loop_.push(ring[k % n]);
            if k < i_end {
                carriers.push(CarrierClass::Circle);
            } else {
                carriers.push(CarrierClass::Line);
            }
            let u = if k == i_start {
                0.0
            } else if k == i_end {
                1.0
            } else {
                let r_k = rad_hats[k % n];
                let ck = dot(r_a, r_k).clamp(-1.0, 1.0);
                let sk = dot(cross(r_a, r_k), normal);
                let alpha = sk.atan2(ck).clamp(0.0, turn);
                super::blend_rewrite::rational_quad_arc_param(alpha, turn)
            };
            loop_uv.push([u, 0.0]);
        }
        loop_.push(inner_ids[(c + 1) % m]);
        carriers.push(CarrierClass::Line);
        loop_uv.push([1.0, 1.0]);
        loop_.push(inner_ids[c]);
        carriers.push(CarrierClass::Line);
        loop_uv.push([0.0, 1.0]);

        let Some(net) = RationalNet::from_parts(
            2,
            1,
            knots_u.clone(),
            knots_v.clone(),
            vec![p0_0, p0_1, p0_2, q0, q1, q2],
            vec![1.0, wu, 1.0, 1.0, wu, 1.0],
            loop_uv,
        ) else {
            return false;
        };
        staged.push(LeafFaceInput {
            loop_,
            carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: Some(net),
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
    }

    pts.extend_from_slice(&inner_pts);
    let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
        face_input_carriers_and_net(pts, &inner_ids, &[], carrier);
    staged.push(LeafFaceInput {
        loop_: inner_ids,
        carriers,
        holes: Vec::new(),
        hole_carriers,
        net,
        outer_uv,
        hole_uvs,
        carrier_id: None,
        span_uv_domain,
    });
    face_inputs.extend(staged);
    true
}

/// Emits exact rational quadratic planar wings along open circular arc runs
/// (e.g. filleted box caps) and keeps the remaining straight-edged interior as
/// a planar polygon, eliminating chord sagitta on coplanar Boolean re-entry.
fn emit_planar_open_arc_wings(
    pts: &mut Vec<[f64; 3]>,
    outer: &[usize],
    carrier: &FaceCarrier,
    edges: &[ResultEdge],
    seg_circle_edge: &HashMap<(usize, usize), usize>,
    twin_face: &HashMap<(usize, usize), usize>,
    face_inputs: &mut Vec<LeafFaceInput>,
) -> bool {
    let FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    } = *carrier
    else {
        return false;
    };
    let n = outer.len();
    if n < 4 {
        return false;
    }
    let mut ring: Vec<usize> = outer.to_vec();
    let mut seg_ei: Vec<Option<usize>> = (0..n)
        .map(|k| seg_circle_edge.get(&(ring[k], ring[(k + 1) % n])).copied())
        .collect();
    if seg_ei.iter().all(Option::is_none) {
        return false;
    }
    let Some(rot) = (0..n).find(|&k| seg_ei[k] != seg_ei[(k + n - 1) % n]) else {
        return false;
    };
    ring.rotate_left(rot);
    seg_ei.rotate_left(rot);

    let to_2d = |p: [f64; 3]| -> [f64; 2] {
        let rel = sub(p, origin);
        [dot(rel, u_axis), dot(rel, v_axis)]
    };
    let poly_2d: Vec<[f64; 2]> = ring
        .iter()
        .filter_map(|&vi| pts.get(vi).copied().map(to_2d))
        .collect();
    if poly_2d.len() != n {
        return false;
    }

    // Collect maximal contiguous circular runs `(a, b, ei)` with `b - a >= 2`.
    // Each run is built as a single connected open O-grid ribbon sharing
    // interior seam vertices across its `<= 90 deg` chunks (zero duplicate
    // vertices and zero zero-width slits on `inner_outer`).
    let mut runs: Vec<(usize, usize, usize, [f64; 3], f64, bool, Vec<usize>)> = Vec::new();
    let mut k = 0;
    while k < n {
        let Some(ei) = seg_ei[k] else {
            k += 1;
            continue;
        };
        let mut end = k + 1;
        while end < n && seg_ei[end] == Some(ei) {
            end += 1;
        }
        if end - k >= 2 {
            if let EdgeCarrier::Circle { center, radius, .. } = edges[ei].carrier {
                if radius > MIN_EXTENT {
                    let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
                    let r_tol = 1.0e-4 * radius + ArithmeticBound::of_coords(&[center]).as_f64(); // H-3: dimensionless radius ratio
                    let mut hats = Vec::with_capacity(end - k + 1);
                    let mut ok = true;
                    for idx in k..=end {
                        let p = pts[ring[idx % n]];
                        let rel = sub(p, c_plane);
                        let rad = sub(rel, scale(normal, dot(rel, normal)));
                        if (norm(rad) - radius).abs() > r_tol {
                            ok = false;
                            break;
                        }
                        if let Some(rh) = normalize(rad) {
                            hats.push(rh);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok && hats.len() >= 3 {
                        let arc_ccw = dot(cross(hats[0], hats[1]), normal) > 0.0;
                        let turn_axis = if arc_ccw { normal } else { neg(normal) };
                        let mut seam_stops = vec![k];
                        for idx in (k + 1)..end {
                            let prev_opp = twin_face
                                .get(&(ring[idx % n], ring[(idx - 1) % n]))
                                .copied();
                            let curr_opp = twin_face
                                .get(&(ring[(idx + 1) % n], ring[idx % n]))
                                .copied();
                            if curr_opp != prev_opp {
                                seam_stops.push(idx);
                            }
                        }
                        seam_stops.push(end);
                        let mut stations = vec![k];
                        for sw in seam_stops.windows(2) {
                            let (sa, sb) = (sw[0], sw[1]);
                            let mut sub_turn = 0.0;
                            for idx in sa..sb {
                                let w0 = hats[idx - k];
                                let w1 = hats[idx + 1 - k];
                                let c = dot(w0, w1).clamp(-1.0, 1.0);
                                let s = dot(cross(w0, w1), turn_axis);
                                let mut a = s.atan2(c);
                                if a <= 0.0 {
                                    a += std::f64::consts::TAU;
                                }
                                sub_turn += a;
                            }
                            let parts = ((sub_turn / (std::f64::consts::FRAC_PI_2 + 0.02)).ceil()
                                as usize)
                                .max(1);
                            let sub_span = sb - sa;
                            for p in 1..=parts {
                                let idx = sa + (p * sub_span) / parts;
                                if idx > *stations.last().unwrap_or(&k) {
                                    stations.push(idx);
                                }
                            }
                        }
                        if stations.len() >= 2 && *stations.last().unwrap_or(&0) == end {
                            runs.push((k, end, ei, c_plane, radius, arc_ccw, stations));
                        }
                    }
                }
            }
        }
        k = end;
    }
    if runs.is_empty() {
        return false;
    }

    let point_in_poly = |p: [f64; 2]| -> bool {
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let a = poly_2d[i];
            let b = poly_2d[j];
            if ((a[1] > p[1]) != (b[1] > p[1]))
                && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
            {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    let seg_dist_sq = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| -> f64 {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let qx = a[0] + t * dx - p[0];
        let qy = a[1] + t * dy - p[1];
        qx * qx + qy * qy
    };
    let orient2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let segs_intersect = |a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]| -> bool {
        let o1 = orient2(a, b, c);
        let o2 = orient2(a, b, d);
        let o3 = orient2(c, d, a);
        let o4 = orient2(c, d, b);
        (o1 * o2 < 0.0) && (o3 * o4 < 0.0)
    };

    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    // Each accepted ribbon replaces `ring[run_start..=run_end]` in `inner_outer`
    // by `[ring[run_start], q_ids[0], ..., q_ids[p], ring[run_end]]`.
    let mut accepted_ribbons: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    let mut accepted_wings: Vec<LeafFaceInput> = Vec::new();
    let mut added_pts: Vec<[f64; 3]> = Vec::new();
    let mut added_pts_2d: Vec<[f64; 2]> = Vec::new();
    let mut added_segs_2d: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let base_pt_len = pts.len();

    for (run_start, run_end, _ei, c_plane, radius, arc_ccw, stations) in runs {
        let turn_axis = if arc_ccw { normal } else { neg(normal) };
        let rad_sign = if arc_ccw { -1.0 } else { 1.0 };
        let mut st_hats: Vec<[f64; 3]> = Vec::with_capacity(stations.len());
        for &st in &stations {
            let Some(rh) = normalize(sub(pts[ring[st % n]], c_plane)) else {
                st_hats.clear();
                break;
            };
            st_hats.push(rh);
        }
        if st_hats.len() != stations.len() {
            continue;
        }
        let mut chunk_turns: Vec<f64> = Vec::with_capacity(stations.len() - 1);
        let mut turns_ok = true;
        for w in st_hats.windows(2) {
            let c_ab = dot(w[0], w[1]).clamp(-1.0, 1.0);
            let s_ab = dot(cross(w[0], w[1]), turn_axis);
            let mut turn = s_ab.atan2(c_ab);
            if turn <= 0.0 {
                turn += std::f64::consts::TAU;
            }
            if !(turn > 1.0e-6 && turn < std::f64::consts::PI - 1.0e-3) {
                turns_ok = false;
                break;
            }
            chunk_turns.push(turn);
        }
        if !turns_ok {
            continue;
        }

        let mut chosen_q: Option<Vec<[f64; 3]>> = None;
        for frac in [0.25_f64, 0.12, 0.05] {
            let r_in = radius + rad_sign * frac * radius;
            if r_in <= 1.0e-5 {
                continue;
            }
            let q_pts: Vec<[f64; 3]> = st_hats
                .iter()
                .map(|&rh| add(c_plane, scale(rh, r_in)))
                .collect();
            let q_2d: Vec<[f64; 2]> = q_pts.iter().copied().map(to_2d).collect();
            let mut valid = q_2d.iter().all(|&q| point_in_poly(q));
            if valid {
                for w in q_2d.windows(2) {
                    let mid = [0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1])];
                    if !point_in_poly(mid) {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid {
                continue;
            }
            let min_clear_sq = (1.0e-4 * radius).powi(2);
            for &q in &q_2d {
                if added_pts_2d.iter().any(|&prev| {
                    let dx = q[0] - prev[0];
                    let dy = q[1] - prev[1];
                    dx * dx + dy * dy <= min_clear_sq
                }) {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }
            let mut cand_segs: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(2 * stations.len());
            for (j, &st) in stations.iter().enumerate() {
                cand_segs.push((poly_2d[st % n], q_2d[j]));
            }
            for w in q_2d.windows(2) {
                cand_segs.push((w[0], w[1]));
            }
            for edge_k in 0..n {
                let ea = poly_2d[edge_k];
                let eb = poly_2d[(edge_k + 1) % n];
                let in_run = edge_k >= run_start && edge_k < run_end;
                if !in_run && q_2d.iter().any(|&q| seg_dist_sq(q, ea, eb) <= min_clear_sq) {
                    valid = false;
                    break;
                }
                for &(sa, sb) in &cand_segs {
                    if segs_intersect(sa, sb, ea, eb) {
                        valid = false;
                        break;
                    }
                }
                if !valid {
                    break;
                }
            }
            if valid {
                for &(pa, pb) in &added_segs_2d {
                    for &(sa, sb) in &cand_segs {
                        if segs_intersect(sa, sb, pa, pb) {
                            valid = false;
                            break;
                        }
                    }
                    if !valid {
                        break;
                    }
                }
            }
            if valid {
                chosen_q = Some(q_pts);
                break;
            }
        }
        let Some(q_pts) = chosen_q else {
            continue;
        };

        let saved_pt_len = added_pts.len();
        let mut q_ids: Vec<usize> = Vec::with_capacity(q_pts.len());
        for &qp in &q_pts {
            q_ids.push(base_pt_len + added_pts.len());
            added_pts.push(qp);
        }

        let mut ribbon_wings: Vec<LeafFaceInput> = Vec::with_capacity(stations.len() - 1);
        let mut ribbon_ok = true;
        for c in 0..(stations.len() - 1) {
            let s0 = stations[c];
            let s1 = stations[c + 1];
            let r_a = st_hats[c];
            let r_b = st_hats[c + 1];
            let turn = chunk_turns[c];
            let wu = (0.5 * turn).cos();
            let Some(r_mid) = normalize(add(r_a, r_b)) else {
                ribbon_ok = false;
                break;
            };
            let p0 = pts[ring[s0 % n]];
            let p1 = pts[ring[s1 % n]];
            let p0_1 = add(c_plane, scale(r_mid, radius / wu));
            let q0 = q_pts[c];
            let q1 = q_pts[c + 1];
            let q_mid = scale(add(q0, q1), 0.5);
            let segs = s1 - s0;
            let mut loop_ = Vec::with_capacity(segs + 3);
            let mut carriers = Vec::with_capacity(segs + 3);
            let mut loop_uv = Vec::with_capacity(segs + 3);
            for idx in s0..=s1 {
                loop_.push(ring[idx % n]);
                if idx < s1 {
                    carriers.push(CarrierClass::Circle);
                } else {
                    carriers.push(CarrierClass::Line);
                }
                let u = if idx == s0 {
                    0.0
                } else if idx == s1 {
                    1.0
                } else {
                    let Some(r_k) = normalize(sub(pts[ring[idx % n]], c_plane)) else {
                        break;
                    };
                    let ck = dot(r_a, r_k).clamp(-1.0, 1.0);
                    let sk = dot(cross(r_a, r_k), turn_axis);
                    let alpha = sk.atan2(ck).clamp(0.0, turn);
                    super::blend_rewrite::rational_quad_arc_param(alpha, turn)
                };
                loop_uv.push([u, 0.0]);
            }
            if loop_uv.len() != segs + 1 {
                ribbon_ok = false;
                break;
            }
            loop_.push(q_ids[c + 1]);
            carriers.push(CarrierClass::Line);
            loop_uv.push([1.0, 1.0]);
            loop_.push(q_ids[c]);
            carriers.push(CarrierClass::Line);
            loop_uv.push([0.0, 1.0]);

            let Some(net) = RationalNet::from_parts(
                2,
                1,
                knots_u.clone(),
                knots_v.clone(),
                vec![p0, p0_1, p1, q0, q_mid, q1],
                vec![1.0, wu, 1.0, 1.0, wu, 1.0],
                loop_uv,
            ) else {
                ribbon_ok = false;
                break;
            };
            ribbon_wings.push(LeafFaceInput {
                loop_,
                carriers,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: Some(net),
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
        }
        if !ribbon_ok {
            added_pts.truncate(saved_pt_len);
            continue;
        }

        let q_2d: Vec<[f64; 2]> = q_pts.iter().copied().map(to_2d).collect();
        for (j, &st) in stations.iter().enumerate() {
            added_segs_2d.push((poly_2d[st % n], q_2d[j]));
        }
        for w in q_2d.windows(2) {
            added_segs_2d.push((w[0], w[1]));
        }
        added_pts_2d.extend(q_2d);
        accepted_wings.extend(ribbon_wings);
        accepted_ribbons.push((run_start, run_end, q_ids));
    }

    if accepted_ribbons.is_empty() {
        return false;
    }

    pts.extend_from_slice(&added_pts);
    let mut inner_outer: Vec<usize> = Vec::with_capacity(n + added_pts.len());
    let mut r_idx = 0;
    let mut idx = 0;
    while idx < n {
        if r_idx < accepted_ribbons.len() && accepted_ribbons[r_idx].0 == idx {
            let (run_start, run_end, q_ids) = &accepted_ribbons[r_idx];
            inner_outer.push(ring[*run_start % n]);
            inner_outer.extend_from_slice(q_ids);
            idx = *run_end;
            r_idx += 1;
        } else {
            inner_outer.push(ring[idx]);
            idx += 1;
        }
    }
    face_inputs.extend(accepted_wings);
    let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
        face_input_carriers_and_net(pts, &inner_outer, &[], carrier);
    face_inputs.push(LeafFaceInput {
        loop_: inner_outer,
        carriers,
        holes: Vec::new(),
        hole_carriers,
        net,
        outer_uv,
        hole_uvs,
        carrier_id: None,
        span_uv_domain,
    });
    true
}

/// Emits exact degree-(2,1) rational circular collar ribbons around any
/// periodic circular outer or hole loop of a holed planar face (e.g. a
/// chamfered/filleted washer, flange, or bored plate), then triangulates only
/// the remaining straight-edged inner annulus so circular rims have zero chord
/// sagitta on coplanar Boolean re-entry.
#[allow(clippy::too_many_arguments)]
fn emit_holed_planar_circular_collars(
    pts: &mut Vec<[f64; 3]>,
    outer: &[usize],
    holes: &[Vec<usize>],
    carrier: &FaceCarrier,
    edges: &[ResultEdge],
    seg_circle_edge: &HashMap<(usize, usize), usize>,
    twin_face: &HashMap<(usize, usize), usize>,
    face_inputs: &mut Vec<LeafFaceInput>,
) -> bool {
    let FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    } = *carrier
    else {
        return false;
    };
    let to_2d = |p: [f64; 3]| -> [f64; 2] {
        let rel = sub(p, origin);
        [dot(rel, u_axis), dot(rel, v_axis)]
    };
    let point_in_loop = |p: [f64; 2], poly: &[[f64; 2]]| -> bool {
        let m = poly.len();
        if m < 3 {
            return false;
        }
        let mut inside = false;
        let mut j = m - 1;
        for i in 0..m {
            let a = poly[i];
            let b = poly[j];
            if ((a[1] > p[1]) != (b[1] > p[1]))
                && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
            {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    let seg_dist_sq = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| -> f64 {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let qx = a[0] + t * dx - p[0];
        let qy = a[1] + t * dy - p[1];
        qx * qx + qy * qy
    };
    let orient2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let segs_intersect = |a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]| -> bool {
        let o1 = orient2(a, b, c);
        let o2 = orient2(a, b, d);
        let o3 = orient2(c, d, a);
        let o4 = orient2(c, d, b);
        (o1 * o2 < 0.0) && (o3 * o4 < 0.0)
    };

    let mut cur_outer: Vec<usize> = outer.to_vec();
    let mut cur_holes: Vec<Vec<usize>> = holes.to_vec();
    let mut cur_outer_2d: Vec<[f64; 2]> = cur_outer
        .iter()
        .filter_map(|&vi| pts.get(vi).copied().map(to_2d))
        .collect();
    if cur_outer_2d.len() != cur_outer.len() {
        return false;
    }
    let mut cur_holes_2d: Vec<Vec<[f64; 2]>> = Vec::with_capacity(cur_holes.len());
    for h in &cur_holes {
        let h2: Vec<[f64; 2]> = h
            .iter()
            .filter_map(|&vi| pts.get(vi).copied().map(to_2d))
            .collect();
        if h2.len() != h.len() {
            return false;
        }
        cur_holes_2d.push(h2);
    }

    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    let base_pt_len = pts.len();
    let mut added_pts: Vec<[f64; 3]> = Vec::new();
    let mut collar_wings: Vec<LeafFaceInput> = Vec::new();

    // Helper: attempt to replace one periodic circular loop (outer or hole `h_idx`)
    // with a seam-aligned collar of degree-(2,1) rational wings and a straight inner polygon.
    let try_build_collar =
        |ring_in: &[usize],
         is_hole: bool,
         active_outer_2d: &[[f64; 2]],
         active_holes_2d: &[Vec<[f64; 2]>],
         skip_hole: Option<usize>,
         cur_pt_base: usize|
         -> Option<(Vec<usize>, Vec<[f64; 3]>, Vec<[f64; 2]>, Vec<LeafFaceInput>)> {
            let n = ring_in.len();
            if n < 4 {
                return None;
            }
            let &ei = seg_circle_edge.get(&(ring_in[0], ring_in[1]))?;
            let EdgeCarrier::Circle {
                center,
                radius,
                periodic: true,
                ..
            } = edges[ei].carrier
            else {
                return None;
            };
            if !(radius > MIN_EXTENT) {
                return None;
            }
            for k in 0..n {
                if seg_circle_edge.get(&(ring_in[k], ring_in[(k + 1) % n])) != Some(&ei) {
                    return None;
                }
            }
            let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
            let r_tol = 1.0e-4 * radius + ArithmeticBound::of_coords(&[center]).as_f64(); // H-3: dimensionless radius ratio
            let mut ring = ring_in.to_vec();
            let mut rad_hats = Vec::with_capacity(n);
            let mut opps = Vec::with_capacity(n);
            for k in 0..n {
                let p = *pts.get(ring[k])?;
                let rel = sub(p, c_plane);
                let rad = sub(rel, scale(normal, dot(rel, normal)));
                if (norm(rad) - radius).abs() > r_tol {
                    return None;
                }
                rad_hats.push(normalize(rad)?);
                opps.push(twin_face.get(&(ring[(k + 1) % n], ring[k])).copied());
            }
            let loop_ccw = dot(cross(rad_hats[0], rad_hats[1]), normal) > 0.0;
            if is_hole && loop_ccw {
                return None;
            }
            if !is_hole && !loop_ccw {
                return None;
            }
            let turn_axis = if loop_ccw { normal } else { neg(normal) };

            if let Some(first_seam) = (0..n).find(|&k| opps[k] != opps[(k + n - 1) % n]) {
                ring.rotate_left(first_seam);
                rad_hats.rotate_left(first_seam);
                opps.rotate_left(first_seam);
            }
            let mut seam_bounds = vec![0usize];
            for k in 1..n {
                if opps[k] != opps[k - 1] {
                    seam_bounds.push(k);
                }
            }
            seam_bounds.push(n);

            let sweep = |i_a: usize, i_b: usize| -> f64 {
                let mut total = 0.0;
                for k in i_a..i_b {
                    let r0 = rad_hats[k % n];
                    let r1 = rad_hats[(k + 1) % n];
                    let c = dot(r0, r1).clamp(-1.0, 1.0);
                    let s = dot(cross(r0, r1), turn_axis);
                    let mut a = s.atan2(c);
                    if a <= 0.0 {
                        a += std::f64::consts::TAU;
                    }
                    total += a;
                }
                total
            };

            // For holes, split into <= 45 deg chunks so the circumscribed inner polygon
            // stays tightly hugging the hole (`1 / cos(22.5 deg) = 1.082`).
            let max_chunk_angle = if is_hole {
                std::f64::consts::FRAC_PI_4 + 0.02
            } else {
                std::f64::consts::FRAC_PI_2 + 0.02
            };
            let mut chunk_bounds = vec![0usize];
            for w in seam_bounds.windows(2) {
                let (a, b) = (w[0], w[1]);
                let turn = sweep(a, b);
                let parts = ((turn / max_chunk_angle).ceil() as usize).max(1);
                let span = b - a;
                for p in 1..=parts {
                    let idx = a + (p * span) / parts;
                    if idx > *chunk_bounds.last().unwrap_or(&0) {
                        chunk_bounds.push(idx);
                    }
                }
            }
            let min_chunks = if is_hole { 8 } else { 4 };
            if chunk_bounds.len() <= min_chunks && n >= min_chunks {
                chunk_bounds = (0..=min_chunks).map(|c| (c * n) / min_chunks).collect();
            }
            let m = chunk_bounds.len().saturating_sub(1);
            if m < 3 {
                return None;
            }
            let mut chunk_turns = Vec::with_capacity(m);
            let mut max_turn = 0.0_f64;
            for c in 0..m {
                let turn = sweep(chunk_bounds[c], chunk_bounds[c + 1]);
                if !(turn > 1.0e-6 && turn < std::f64::consts::PI - 1.0e-3) {
                    return None;
                }
                max_turn = max_turn.max(turn);
                chunk_turns.push(turn);
            }
            let cos_half_max = (0.5 * max_turn).cos();
            if !(cos_half_max > 0.1) {
                return None;
            }

            let in_holed_face = |p: [f64; 2]| -> bool {
                if !point_in_loop(p, active_outer_2d) {
                    return false;
                }
                for h2 in active_holes_2d {
                    if point_in_loop(p, h2) {
                        return false;
                    }
                }
                true
            };

            let mut chosen_inner: Option<(Vec<[f64; 3]>, Vec<[f64; 2]>)> = None;
            for frac in [0.18_f64, 0.10, 0.04, 0.015] {
                let r_in = if is_hole {
                    // Divide by `cos(max_turn / 2)` so every straight inner chord
                    // midpoint stays strictly outside the circular hole by >= `frac * radius`.
                    (radius * (1.0 + frac)) / cos_half_max
                } else {
                    radius * (1.0 - frac)
                };
                if r_in <= MIN_EXTENT {
                    continue;
                }
                let inner_pts: Vec<[f64; 3]> = (0..m)
                    .map(|c| add(c_plane, scale(rad_hats[chunk_bounds[c] % n], r_in)))
                    .collect();
                let inner_2d: Vec<[f64; 2]> = inner_pts.iter().copied().map(to_2d).collect();
                let mut valid = inner_2d.iter().all(|&p| in_holed_face(p));
                if valid {
                    for c in 0..m {
                        let a = inner_2d[c];
                        let b = inner_2d[(c + 1) % m];
                        let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
                        if !in_holed_face(mid) {
                            valid = false;
                            break;
                        }
                    }
                }
                if !valid {
                    continue;
                }
                let min_clear_sq = (1.0e-4 * radius).powi(2);
                let mut cand_segs: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(2 * m);
                for c in 0..m {
                    cand_segs.push((to_2d(pts[ring[chunk_bounds[c] % n]]), inner_2d[c]));
                    cand_segs.push((inner_2d[c], inner_2d[(c + 1) % m]));
                }
                // Check clearance and non-intersection against all other boundary loops.
                let check_other_loop = |other_2d: &[[f64; 2]]| -> bool {
                    let len = other_2d.len();
                    for j in 0..len {
                        let ea = other_2d[j];
                        let eb = other_2d[(j + 1) % len];
                        if inner_2d
                            .iter()
                            .any(|&p| seg_dist_sq(p, ea, eb) <= min_clear_sq)
                        {
                            return false;
                        }
                        if cand_segs
                            .iter()
                            .any(|&(sa, sb)| segs_intersect(sa, sb, ea, eb))
                        {
                            return false;
                        }
                    }
                    true
                };
                if is_hole && !check_other_loop(active_outer_2d) {
                    valid = false;
                }
                if valid {
                    for (hi, h2) in active_holes_2d.iter().enumerate() {
                        if skip_hole == Some(hi) {
                            continue;
                        }
                        if !check_other_loop(h2) {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid {
                    chosen_inner = Some((inner_pts, inner_2d));
                    break;
                }
            }
            let (inner_pts, inner_2d) = chosen_inner?;
            let inner_ids: Vec<usize> = (0..m).map(|c| cur_pt_base + c).collect();

            let mut wings = Vec::with_capacity(m);
            for c in 0..m {
                let i_start = chunk_bounds[c];
                let i_end = chunk_bounds[c + 1];
                let turn = chunk_turns[c];
                let wu = (0.5 * turn).cos();
                let r_a = rad_hats[i_start % n];
                let r_b = rad_hats[i_end % n];
                let r_mid = normalize(add(r_a, r_b))?;
                let p0_0 = pts[ring[i_start % n]];
                let p0_1 = add(c_plane, scale(r_mid, radius / wu));
                let p0_2 = pts[ring[i_end % n]];
                let q0 = inner_pts[c];
                let q2 = inner_pts[(c + 1) % m];
                let q1 = scale(add(q0, q2), 0.5);

                let segs = i_end - i_start;
                let mut loop_ = Vec::with_capacity(segs + 3);
                let mut carriers = Vec::with_capacity(segs + 3);
                let mut loop_uv = Vec::with_capacity(segs + 3);
                for k in i_start..=i_end {
                    loop_.push(ring[k % n]);
                    if k < i_end {
                        carriers.push(CarrierClass::Circle);
                    } else {
                        carriers.push(CarrierClass::Line);
                    }
                    let u = if k == i_start {
                        0.0
                    } else if k == i_end {
                        1.0
                    } else {
                        let r_k = rad_hats[k % n];
                        let ck = dot(r_a, r_k).clamp(-1.0, 1.0);
                        let sk = dot(cross(r_a, r_k), turn_axis);
                        let alpha = sk.atan2(ck).clamp(0.0, turn);
                        super::blend_rewrite::rational_quad_arc_param(alpha, turn)
                    };
                    loop_uv.push([u, 0.0]);
                }
                loop_.push(inner_ids[(c + 1) % m]);
                carriers.push(CarrierClass::Line);
                loop_uv.push([1.0, 1.0]);
                loop_.push(inner_ids[c]);
                carriers.push(CarrierClass::Line);
                loop_uv.push([0.0, 1.0]);

                let net = RationalNet::from_parts(
                    2,
                    1,
                    knots_u.clone(),
                    knots_v.clone(),
                    vec![p0_0, p0_1, p0_2, q0, q1, q2],
                    vec![1.0, wu, 1.0, 1.0, wu, 1.0],
                    loop_uv,
                )?;
                wings.push(LeafFaceInput {
                    loop_,
                    carriers,
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net: Some(net),
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
            Some((inner_ids, inner_pts, inner_2d, wings))
        };

    if let Some((new_ids, new_pts, new_2d, wings)) = try_build_collar(
        &cur_outer,
        false,
        &cur_outer_2d,
        &cur_holes_2d,
        None,
        base_pt_len + added_pts.len(),
    ) {
        added_pts.extend(new_pts);
        collar_wings.extend(wings);
        cur_outer = new_ids;
        cur_outer_2d = new_2d;
    }

    for hi in 0..cur_holes.len() {
        if let Some((new_ids, new_pts, new_2d, wings)) = try_build_collar(
            &cur_holes[hi],
            true,
            &cur_outer_2d,
            &cur_holes_2d,
            Some(hi),
            base_pt_len + added_pts.len(),
        ) {
            added_pts.extend(new_pts);
            collar_wings.extend(wings);
            cur_holes[hi] = new_ids;
            cur_holes_2d[hi] = new_2d;
        }
    }

    if collar_wings.is_empty() {
        return false;
    }

    let mut flat_indices: Vec<usize> =
        Vec::with_capacity(cur_outer.len() + cur_holes.iter().map(Vec::len).sum::<usize>());
    flat_indices.extend_from_slice(&cur_outer);
    for h in &cur_holes {
        flat_indices.extend_from_slice(h);
    }
    let hole_slices: Vec<&[[f64; 2]]> = cur_holes_2d.iter().map(Vec::as_slice).collect();
    let Ok(tri_res) = truck_certified::formal::planar_holes::triangulate_polygon_with_holes_2d(
        &cur_outer_2d,
        &hole_slices,
    ) else {
        return false;
    };
    if tri_res.triangles.is_empty() {
        return false;
    }
    let mut flat_2d: Vec<[f64; 2]> = Vec::with_capacity(flat_indices.len());
    flat_2d.extend_from_slice(&cur_outer_2d);
    for h2 in &cur_holes_2d {
        flat_2d.extend_from_slice(h2);
    }
    let mut tri_loops: Vec<Vec<usize>> = Vec::with_capacity(tri_res.triangles.len());
    for [a, b, c] in tri_res.triangles {
        let (Some(&ga), Some(&gb), Some(&gc)) = (
            flat_indices.get(a),
            flat_indices.get(b),
            flat_indices.get(c),
        ) else {
            return false;
        };
        let (Some(&pa), Some(&pb), Some(&pc)) = (flat_2d.get(a), flat_2d.get(b), flat_2d.get(c))
        else {
            return false;
        };
        if orient2(pa, pb, pc) >= 0.0 {
            tri_loops.push(vec![ga, gb, gc]);
        } else {
            tri_loops.push(vec![ga, gc, gb]);
        }
    }

    pts.extend_from_slice(&added_pts);
    face_inputs.extend(collar_wings);
    for tri_loop in tri_loops {
        let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
            face_input_carriers_and_net(pts, &tri_loop, &[], carrier);
        face_inputs.push(LeafFaceInput {
            loop_: tri_loop,
            carriers,
            holes: Vec::new(),
            hole_carriers,
            net,
            outer_uv,
            hole_uvs,
            carrier_id: None,
            span_uv_domain,
        });
    }
    true
}

/// Classifies the exact surface carrier of an assembled face from its vertices
/// and optional source face (from R1 leaves).
fn classify_face_carrier(
    vertices: &[[f64; 3]],
    face: &super::nary::LeafFace,
    src_net: Option<&RationalNet>,
    src_proj: Option<CarrierProjection>,
    _scale_ref: f64,
) -> FaceCarrier {
    let outer = face.outer_loop();
    let newell = loop_newell(vertices, outer);
    let loop_normal = normalize(newell);

    // Check if the face carries a rational net directly or via its source face.
    let net_opt = face.net().or(src_net);

    // 1. Check planarity: authored PlanarFrame OR all vertices + net control points coplanar.
    let authored_planar = face.span_uv_domain().or(src_proj);
    if let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) = authored_planar {
        if let Some(mut n) = normalize(cross(e1, e2)).or(loop_normal) {
            if let Some(ln) = loop_normal {
                if dot(n, ln) < 0.0 {
                    n = neg(n);
                }
            }
            let (u_axis, v_axis) = plane_basis(n);
            return FaceCarrier::Plane {
                origin,
                normal: n,
                u_axis,
                v_axis,
            };
        }
    }

    // Prefer the full-patch net normal when available so high-aspect slivers
    // at far transforms do not tilt `loop_normal` out of `PLANAR_FIT_RATIO`.
    let net_normal = net_opt
        .and_then(|net| net.eval_jet_uv([0.5, 0.5]))
        .and_then(|(_, du, dv)| normalize(cross(du, dv)))
        .map(|mut n| {
            if let Some(ln) = loop_normal {
                if dot(n, ln) < 0.0 {
                    n = neg(n);
                }
            }
            n
        });
    if let Some(n) = net_normal.or(loop_normal) {
        let p0 = vertices[outer[0]];
        let mut patch_span = 0.0_f64;
        let mut coord_mag = 0.0_f64;
        for &vi in face.all_loops().flatten() {
            let p = vertices[vi];
            for c in p {
                if c.is_finite() {
                    coord_mag = coord_mag.max(c.abs());
                }
            }
            let d = norm(sub(p, p0));
            if d.is_finite() {
                patch_span = patch_span.max(d);
            }
        }
        if let Some(net) = net_opt {
            for &cp in net.points() {
                for c in cp {
                    if c.is_finite() {
                        coord_mag = coord_mag.max(c.abs());
                    }
                }
                let d = norm(sub(cp, p0));
                if d.is_finite() {
                    patch_span = patch_span.max(d);
                }
            }
        }
        let tol = PLANAR_FIT_RATIO * patch_span + 64.0 * f64::EPSILON * coord_mag;
        let verts_planar = face
            .all_loops()
            .flatten()
            .all(|&vi| dot(sub(vertices[vi], p0), n).abs() <= tol);
        let net_planar = net_opt.is_none_or(|net| {
            net.points()
                .iter()
                .all(|&cp| dot(sub(cp, p0), n).abs() <= tol)
        });
        if verts_planar && net_planar {
            let (u_axis, v_axis) = plane_basis(n);
            return FaceCarrier::Plane {
                origin: p0,
                normal: n,
                u_axis,
                v_axis,
            };
        }
    }

    // 2. Try analytic recognition on rational quadric nets (Cylinder, Sphere, Torus, Cone).
    if let Some(net) = net_opt {
        let (du, dv) = net.degrees();
        let is_quadric_candidate =
            du <= 2 && dv <= 2 && net.knots_u().len() <= 6 && net.knots_v().len() <= 6;
        let is_cobb_sphere_candidate =
            du == 4 && dv == 4 && net.knots_u().len() <= 10 && net.knots_v().len() <= 10;
        // A trimmed face keeps its source net only with a chart loop that
        // matches its own boundary; the net's volume and re-entry use it.
        let clipped_net = recover_face_net(vertices, face, net);
        if is_quadric_candidate {
            if let Some(cyl) =
                recognize_cylinder_from_net(vertices, outer, net, clipped_net.clone(), _scale_ref)
            {
                return cyl;
            }
            if let Some(sph) =
                recognize_sphere_from_net(vertices, outer, net, clipped_net.clone(), _scale_ref)
            {
                return sph;
            }
            if let Some(tor) =
                recognize_torus_from_net(vertices, outer, net, clipped_net.clone(), _scale_ref)
            {
                return tor;
            }
            if let Some(cone) =
                recognize_cone_from_net(vertices, outer, net, clipped_net.clone(), _scale_ref)
            {
                return cone;
            }
        } else if is_cobb_sphere_candidate {
            if let Some(sph) =
                recognize_sphere_from_net(vertices, outer, net, clipped_net.clone(), _scale_ref)
            {
                return sph;
            }
        }
        if let Some(cn) = clipped_net {
            return FaceCarrier::Rational { net: cn };
        }
        // Only fall back to the unclipped source net if its loop actually
        // matches this face's vertices (otherwise exact_volume_and_area would
        // integrate the entire untrimmed source patch).
        let (patch_span, arith) = net_span_and_arith(net);
        let net_tol = CARRIER_FIT_RATIO * patch_span + arith;
        let net_matches_outer = net.loop_uv().len() == outer.len()
            && net.loop_uv().iter().zip(outer.iter()).all(|(&uv, &vi)| {
                let Some(v) = vertices.get(vi) else {
                    return false;
                };
                let Some(q) = net.eval_uv(uv) else {
                    return false;
                };
                let d =
                    ((q[0] - v[0]).powi(2) + (q[1] - v[1]).powi(2) + (q[2] - v[2]).powi(2)).sqrt();
                d <= net_tol
            });
        if net_matches_outer {
            return FaceCarrier::Rational { net: net.clone() };
        }
        super::witness::event("result_table", "unclipped_net_rejected"); // @witness(result_table.unclipped_net_rejected)
    }

    FaceCarrier::Faceted
}

/// The assembled boundary of `realized` with each face that lacks a net
/// given its source face's net, clipped to the face's own loop, so a
/// tessellation refines curved faces instead of triangulating their corners.
/// `None` when `realized` has no assembled boundary or no source hints, or
/// when no face gains a net (the assembled boundary is then already the
/// best available).
pub fn assembled_with_source_nets(realized: &super::nary::Realized) -> Option<LeafBoundary> {
    let boundary = realized.assembled()?;
    let hints = realized.source_hints()?;
    let vertices = boundary.vertices();
    let mut attached = 0usize;
    let inputs: Vec<LeafFaceInput> = boundary
        .faces()
        .iter()
        .enumerate()
        .map(|(fi, face)| {
            let net = face.net().cloned().or_else(|| {
                let source = hints.get(fi)?.net.as_ref()?;
                let clipped = recover_face_net(vertices, face, source)?;
                attached += 1;
                Some(clipped)
            });
            LeafFaceInput {
                loop_: face.loop_().to_vec(),
                carriers: face.carriers().to_vec(),
                holes: face.holes().to_vec(),
                hole_carriers: face.hole_carriers().to_vec(),
                net,
                outer_uv: face.outer_uv().to_vec(),
                hole_uvs: face.hole_uvs().to_vec(),
                carrier_id: face.carrier_id(),
                span_uv_domain: face.span_uv_domain(),
            }
        })
        .collect();
    if attached == 0 {
        return None;
    }
    LeafBoundary::from_face_inputs(vertices.to_vec(), inputs)
}

/// Attempts to build a clipped [`RationalNet`] whose `loop_uv` matches
/// `face.outer_loop()`. A face with holes keeps them out of the net: its hole
/// loops map onto the same chart with [`loop_uv_on_net`].
fn recover_face_net(
    vertices: &[[f64; 3]],
    face: &super::nary::LeafFace,
    src_net: &RationalNet,
) -> Option<RationalNet> {
    let outer = face.outer_loop();
    // Fast check: if the source net's own loop_uv already evaluates to `outer`, keep it.
    let (net_span, arith) = net_span_and_arith(src_net);
    let fast_tol = CARRIER_FIT_RATIO * net_span + arith;
    if src_net.loop_uv().len() == outer.len() {
        let mut exact = true;
        for (&vi, &uv) in outer.iter().zip(src_net.loop_uv().iter()) {
            let Some(ep) = src_net.eval_uv(uv) else {
                exact = false;
                break;
            };
            let p = vertices[vi];
            if norm(sub(ep, p)) > fast_tol {
                exact = false;
                break;
            }
        }
        if exact {
            return Some(src_net.clone());
        }
    }
    let loop_uv = loop_uv_on_net(vertices, outer, src_net)?;
    let (du, dv) = src_net.degrees();
    RationalNet::from_parts(
        du,
        dv,
        src_net.knots_u().to_vec(),
        src_net.knots_v().to_vec(),
        src_net.points().to_vec(),
        src_net.weights().to_vec(),
        loop_uv,
    )
}

/// The chart parameters of the vertices of `loop_` on `net`, each within
/// `1e-4 * (1 + |p|)` of its vertex; `None` when any vertex is off the net.
pub(crate) fn loop_uv_on_net(
    vertices: &[[f64; 3]],
    loop_: &[usize],
    net: &RationalNet,
) -> Option<Vec<[f64; 2]>> {
    // Invert each loop vertex onto the net, warm-starting from the
    // previous vertex's UV and caching the 9x9 coarse seed grid once per face.
    let mut loop_uv = Vec::with_capacity(loop_.len());
    let mut cached_grid: Option<Vec<([f64; 2], [f64; 3])>> = None;
    let mut prev_uv: Option<[f64; 2]> = None;
    let (net_span, arith) = net_span_and_arith(net);
    let tol = UV_INVERT_RATIO * net_span + arith;
    for &vi in loop_ {
        let p = vertices[vi];
        let mut found: Option<[f64; 2]> = None;
        if let Some(seed) = prev_uv {
            if let Some(uv) = gauss_newton_uv_on_net(net, p, seed) {
                if let Some(ep) = net.eval_uv(uv) {
                    if norm(sub(ep, p)) <= tol {
                        found = Some(uv);
                    }
                }
            }
        }
        let uv = match found {
            Some(uv) => uv,
            None => {
                let grid = cached_grid.get_or_insert_with(|| sample_coarse_net_grid(net));
                let seed = nearest_grid_seed(grid, p);
                let uv = gauss_newton_uv_on_net(net, p, seed)?;
                let ep = net.eval_uv(uv)?;
                if norm(sub(ep, p)) > tol {
                    return None;
                }
                uv
            }
        };
        prev_uv = Some(uv);
        loop_uv.push(uv);
    }
    Some(loop_uv)
}

fn sample_coarse_net_grid(net: &RationalNet) -> Vec<([f64; 2], [f64; 3])> {
    const GRID: usize = 8;
    let mut samples = Vec::with_capacity((GRID + 1) * (GRID + 1));
    for iu in 0..=GRID {
        let u = iu as f64 / GRID as f64;
        for iv in 0..=GRID {
            let v = iv as f64 / GRID as f64;
            if let Some(p) = net.eval_uv([u, v]) {
                samples.push(([u, v], p));
            }
        }
    }
    samples
}

fn nearest_grid_seed(grid: &[([f64; 2], [f64; 3])], target: [f64; 3]) -> [f64; 2] {
    let mut best_uv = [0.5, 0.5];
    let mut best_d2 = f64::INFINITY;
    for &(uv, p) in grid {
        let d2 = dist2(p, target);
        if d2 < best_d2 {
            best_d2 = d2;
            best_uv = uv;
        }
    }
    best_uv
}

fn gauss_newton_uv_on_net(
    net: &RationalNet,
    target: [f64; 3],
    seed_uv: [f64; 2],
) -> Option<[f64; 2]> {
    let mut uv = seed_uv;
    let (net_span, arith) = net_span_and_arith(net);
    let eps = (NET_RESIDUAL_RATIO * net_span).max(arith * 0.01);
    for _ in 0..12 {
        let (p, du, dv) = net.eval_jet_uv(uv)?;
        let r = sub(p, target);
        if norm(r) < eps {
            break;
        }
        let j00 = dot(du, du);
        let j01 = dot(du, dv);
        let j11 = dot(dv, dv);
        let det = j00 * j11 - j01 * j01;
        let det_tol = NET_RESIDUAL_RATIO * (j00 * j11).max(1.0e-30); // H-3: dimensionless Jacobian rank check
        if det.abs() <= det_tol {
            break;
        }
        let b0 = -dot(du, r);
        let b1 = -dot(dv, r);
        let step_u = (j11 * b0 - j01 * b1) / det;
        let step_v = (-j01 * b0 + j00 * b1) / det;
        uv[0] = (uv[0] + step_u).clamp(0.0, 1.0);
        uv[1] = (uv[1] + step_v).clamp(0.0, 1.0);
    }
    Some(uv)
}

fn invert_point_on_net(net: &RationalNet, target: [f64; 3]) -> Option<[f64; 2]> {
    let uv = closest_uv_on_net(net, target)?;
    let p = net.eval_uv(uv)?;
    let (net_span, arith) = net_span_and_arith(net);
    let tol = UV_INVERT_RATIO * net_span + arith;
    (norm(sub(p, target)) <= tol).then_some(uv)
}

/// The chart parameter of the point of `net` nearest `target` (coarse grid
/// seed, Gauss-Newton, clamped to the unit square), without requiring that
/// `target` lie on the net.
fn closest_uv_on_net(net: &RationalNet, target: [f64; 3]) -> Option<[f64; 2]> {
    let grid = sample_coarse_net_grid(net);
    let seed = nearest_grid_seed(&grid, target);
    gauss_newton_uv_on_net(net, target, seed)
}

/// Recognizes an exact circular cylinder from a [`RationalNet`].
fn recognize_cylinder_from_net(
    vertices: &[[f64; 3]],
    outer: &[usize],
    net: &RationalNet,
    clipped_net: Option<RationalNet>,
    _scale_ref: f64,
) -> Option<FaceCarrier> {
    let (patch_span, arith) = net_span_and_arith(net);
    let tol = CARRIER_FIT_RATIO * patch_span + arith;
    let min_radius = (1.0e-9 * patch_span).max(MIN_EXTENT); // H-3: relative non-degenerate radius floor
                                                            // Try both orientations: circular along u (ruling along v) and circular along v (ruling along u).
    for swap in [false, true] {
        let eval = |s: f64, t: f64| {
            if swap {
                net.eval_uv([t, s])
            } else {
                net.eval_uv([s, t])
            }
        };
        let p0 = eval(0.0, 0.0)?;
        let p1 = eval(0.5, 0.0)?;
        let p2 = eval(1.0, 0.0)?;
        let q0 = eval(0.0, 1.0)?;
        let q1 = eval(0.5, 1.0)?;
        let q2 = eval(1.0, 1.0)?;
        let (center0, axis, radius) = circumcircle_3d(p0, p1, p2)?;
        if !(radius > min_radius && radius.is_finite()) {
            continue;
        }
        // Check rulings are parallel to `axis`.
        let r0 = sub(q0, p0);
        let r1 = sub(q1, p1);
        let r2 = sub(q2, p2);
        let h0 = dot(r0, axis);
        if norm(sub(r0, scale(axis, h0))) > tol
            || norm(sub(r1, scale(axis, dot(r1, axis)))) > tol
            || norm(sub(r2, scale(axis, dot(r2, axis)))) > tol
        {
            continue;
        }
        // Verify a 5x5 grid lies on the cylinder within `tol`.
        let mut ok = true;
        for iu in 0..=4 {
            let s = iu as f64 / 4.0;
            for iv in 0..=4 {
                let t = iv as f64 / 4.0;
                let Some(p) = eval(s, t) else {
                    ok = false;
                    break;
                };
                let rel = sub(p, center0);
                let rad = sub(rel, scale(axis, dot(rel, axis)));
                if (norm(rad) - radius).abs() > tol {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        // Verify assembled loop vertices also lie on this cylinder.
        if !outer.iter().all(|&vi| {
            let rel = sub(vertices[vi], center0);
            let rad = sub(rel, scale(axis, dot(rel, axis)));
            (norm(rad) - radius).abs() <= tol * 10.0
        }) {
            continue;
        }
        // Determine outward radial orientation from the assembled face's outward Newell normal.
        let outward_radial = determine_cylinder_outward(vertices, outer, center0, axis);
        return Some(FaceCarrier::Cylinder {
            origin: center0,
            axis,
            radius,
            outward_radial,
            net: clipped_net,
        });
    }
    None
}

fn determine_cylinder_outward(
    vertices: &[[f64; 3]],
    outer: &[usize],
    origin: [f64; 3],
    axis: [f64; 3],
) -> bool {
    let n = outer.len();
    let mut score = 0.0;
    for i in 0..n {
        let a = vertices[outer[i]];
        let b = vertices[outer[(i + 1) % n]];
        let c = vertices[outer[(i + 2) % n]];
        let tri_n = cross(sub(b, a), sub(c, a));
        let mid = scale(add(add(a, b), c), 1.0 / 3.0);
        let rel = sub(mid, origin);
        let rad = sub(rel, scale(axis, dot(rel, axis)));
        score += dot(tri_n, rad);
    }
    score >= 0.0
}

fn recognize_sphere_from_net(
    vertices: &[[f64; 3]],
    outer: &[usize],
    net: &RationalNet,
    clipped_net: Option<RationalNet>,
    _scale_ref: f64,
) -> Option<FaceCarrier> {
    let (patch_span, arith) = net_span_and_arith(net);
    let tol = CARRIER_FIT_RATIO * patch_span + arith;
    let min_radius = (1.0e-9 * patch_span).max(MIN_EXTENT); // H-3: relative non-degenerate radius floor
                                                            // Estimate center from normal lines at two distinct interior points.
    let (p0, du0, dv0) = net.eval_jet_uv([0.25, 0.25])?;
    let (p1, du1, dv1) = net.eval_jet_uv([0.75, 0.75])?;
    let n0 = normalize(cross(du0, dv0))?;
    let n1 = normalize(cross(du1, dv1))?;
    if dot(n0, n1).abs() > 1.0 - 1.0e-4 {
        return None;
    }
    let (c0, c1) = closest_points_on_lines(p0, n0, p1, n1)?;
    if norm(sub(c0, c1)) > tol * 5.0 {
        return None;
    }
    let p_ref = p0;
    let mut dc = sub(scale(add(c0, c1), 0.5), p_ref);
    let mut radius = norm(dc);
    if !(radius > min_radius && radius.is_finite()) {
        return None;
    }
    let mut samples_p = Vec::with_capacity(25);
    for iu in 0..=4 {
        let u = iu as f64 / 4.0;
        for iv in 0..=4 {
            let v = iv as f64 / 4.0;
            samples_p.push(net.eval_uv([u, v])?);
        }
    }
    // Refine (dc, radius) in p_ref-centered coords to avoid FAR cancellation.
    for _ in 0..4 {
        let mut a = [[0.0_f64; 4]; 4];
        let mut b = [0.0_f64; 4];
        for &p in &samples_p {
            let d = sub(sub(p, p_ref), dc);
            let dist = norm(d);
            let dist_floor = min_radius * 1.0e-6; // H-3: relative zero-distance guard
            if dist <= dist_floor {
                continue;
            }
            let u = scale(d, 1.0 / dist);
            let res = dist - radius;
            let row = [-u[0], -u[1], -u[2], -1.0];
            for i in 0..4 {
                b[i] -= row[i] * res;
                for j in 0..4 {
                    a[i][j] += row[i] * row[j];
                }
            }
        }
        let Some(step) = solve_4x4(a, b) else {
            break;
        };
        if !step.iter().all(|v| v.is_finite()) {
            break;
        }
        let step_dc = norm([step[0], step[1], step[2]]);
        let next_r = radius + step[3];
        if step_dc > 10.0 * patch_span || !(next_r > min_radius) {
            break;
        }
        dc = [dc[0] + step[0], dc[1] + step[1], dc[2] + step[2]];
        radius = next_r;
    }
    let center = add(p_ref, dc);
    if !(radius > min_radius && radius.is_finite()) {
        return None;
    }
    for iu in 0..=4 {
        let u = iu as f64 / 4.0;
        for iv in 0..=4 {
            let v = iv as f64 / 4.0;
            let p = samples_p[iu * 5 + iv];
            if (norm(sub(p, center)) - radius).abs() > tol {
                return None;
            }
            if (1..=3).contains(&iu) && (1..=3).contains(&iv) {
                let (pj, du, dv) = net.eval_jet_uv([u, v])?;
                let n_surf = normalize(cross(du, dv))?;
                let radial_unit = normalize(sub(pj, center))?;
                if 1.0 - dot(n_surf, radial_unit).abs() > CARRIER_FIT_RATIO {
                    return None;
                }
            }
        }
    }
    if !outer
        .iter()
        .all(|&vi| (norm(sub(vertices[vi], center)) - radius).abs() <= tol * 10.0)
    {
        return None;
    }
    let mut score = 0.0;
    let n = outer.len();
    for i in 0..n {
        let a = vertices[outer[i]];
        let b = vertices[outer[(i + 1) % n]];
        let c = vertices[outer[(i + 2) % n]];
        let tri_n = cross(sub(b, a), sub(c, a));
        let mid = scale(add(add(a, b), c), 1.0 / 3.0);
        score += dot(tri_n, sub(mid, center));
    }
    Some(FaceCarrier::Sphere {
        center,
        radius,
        outward_radial: score >= 0.0,
        net: clipped_net,
    })
}

fn recognize_torus_from_net(
    vertices: &[[f64; 3]],
    outer: &[usize],
    net: &RationalNet,
    clipped_net: Option<RationalNet>,
    _scale_ref: f64,
) -> Option<FaceCarrier> {
    let (du, dv) = net.degrees();
    if du < 2 || dv < 2 {
        return None;
    }
    let (patch_span, arith) = net_span_and_arith(net);
    let tol = CARRIER_FIT_RATIO * patch_span + arith;
    let min_radius = (1.0e-9 * patch_span).max(MIN_EXTENT); // H-3: relative non-degenerate radius floor
                                                            // Try u = tube section circle, v = revolution circle (and vice versa).
    for swap in [false, true] {
        let eval = |s: f64, t: f64| {
            if swap {
                net.eval_uv([t, s])
            } else {
                net.eval_uv([s, t])
            }
        };
        let (c0, _, minor0) = circumcircle_3d(eval(0.0, 0.0)?, eval(0.5, 0.0)?, eval(1.0, 0.0)?)?;
        let (c1, _, minor1) = circumcircle_3d(eval(0.0, 0.5)?, eval(0.5, 0.5)?, eval(1.0, 0.5)?)?;
        let (c2, _, minor2) = circumcircle_3d(eval(0.0, 1.0)?, eval(0.5, 1.0)?, eval(1.0, 1.0)?)?;
        if (minor0 - minor1).abs() > tol || (minor0 - minor2).abs() > tol || minor0 < min_radius {
            continue;
        }
        let (center, axis, major) = circumcircle_3d(c0, c1, c2)?;
        if major < min_radius {
            continue;
        }
        let mut ok = true;
        for iu in 0..=4 {
            let s = iu as f64 / 4.0;
            for iv in 0..=4 {
                let t = iv as f64 / 4.0;
                let Some(p) = eval(s, t) else {
                    ok = false;
                    break;
                };
                let rel = sub(p, center);
                let h = dot(rel, axis);
                let radial = sub(rel, scale(axis, h));
                let rho = norm(radial);
                let dist_tube = ((rho - major).powi(2) + h * h).sqrt();
                if (dist_tube - minor0).abs() > tol {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        // Orientation from assembled face normal vs outward tube radial.
        let mut score = 0.0;
        let n = outer.len();
        for i in 0..n {
            let a = vertices[outer[i]];
            let b = vertices[outer[(i + 1) % n]];
            let c = vertices[outer[(i + 2) % n]];
            let tri_n = cross(sub(b, a), sub(c, a));
            let mid = scale(add(add(a, b), c), 1.0 / 3.0);
            let rel = sub(mid, center);
            let h = dot(rel, axis);
            let radial = sub(rel, scale(axis, h));
            if let Some(r_hat) = normalize(radial) {
                let tc = add(center, scale(r_hat, major));
                score += dot(tri_n, sub(mid, tc));
            }
        }
        return Some(FaceCarrier::Torus {
            center,
            axis,
            major_radius: major,
            minor_radius: minor0,
            outward_radial: score >= 0.0,
            net: clipped_net,
        });
    }
    None
}

fn recognize_cone_from_net(
    vertices: &[[f64; 3]],
    outer: &[usize],
    net: &RationalNet,
    clipped_net: Option<RationalNet>,
    _scale_ref: f64,
) -> Option<FaceCarrier> {
    let (patch_span, arith) = net_span_and_arith(net);
    let tol = CARRIER_FIT_RATIO * patch_span + arith;
    for swap in [false, true] {
        let eval = |s: f64, t: f64| {
            if swap {
                net.eval_uv([t, s])
            } else {
                net.eval_uv([s, t])
            }
        };
        let (c0, a0, r0) = circumcircle_3d(eval(0.0, 0.2)?, eval(0.5, 0.2)?, eval(1.0, 0.2)?)?;
        let (c1, a1, r1) = circumcircle_3d(eval(0.0, 0.8)?, eval(0.5, 0.8)?, eval(1.0, 0.8)?)?;
        if (r0 - r1).abs() <= tol || dot(a0, a1).abs() < 1.0 - 1.0e-6 {
            continue;
        }
        let dc = sub(c1, c0);
        let dh = dot(dc, a0);
        if dh.abs() <= tol || norm(sub(dc, scale(a0, dh))) > tol {
            continue;
        }
        let t_apex = -r0 / (r1 - r0);
        let apex = add(c0, scale(dc, t_apex));
        let slope = (r1 - r0).abs() / dh.abs();
        let half_angle = slope.atan();
        let mut ok = true;
        for iu in 0..=4 {
            let s = iu as f64 / 4.0;
            for iv in 0..=4 {
                let t = iv as f64 / 4.0;
                let Some(p) = eval(s, t) else {
                    ok = false;
                    break;
                };
                let rel = sub(p, apex);
                let h = dot(rel, a0).abs();
                let rad = norm(sub(rel, scale(a0, dot(rel, a0))));
                if (rad - h * slope).abs() > tol {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        let outward_radial = determine_cylinder_outward(vertices, outer, apex, a0);
        return Some(FaceCarrier::Cone {
            apex,
            axis: a0,
            half_angle,
            outward_radial,
            net: clipped_net,
        });
    }
    None
}

/// Merges edge-adjacent coplanar planar faces (cylinder pie-slice caps, DCEL
/// hole-cut planar halves, coplanar union faces) into canonical single planar
/// faces (with interior holes recovered by half-edge cancellation), audited by
/// `LeafBoundary::from_face_inputs` and `homology_passes`.
fn merge_coplanar_planar_faces(
    vertices: &[ResultVertex],
    faces: &[ResultFace],
    scale_ref: f64,
) -> Option<(Vec<ResultVertex>, Vec<ResultFace>, LeafBoundary)> {
    let n = faces.len();
    let mut half_edge_owner: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for lp in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                half_edge_owner.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }

    let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (&(a, b), &fi) in &half_edge_owner {
        if a >= b {
            continue;
        }
        let Some(&fj) = half_edge_owner.get(&(b, a)) else {
            continue;
        };
        if fi == fj {
            continue;
        }
        if matches!(faces[fi].carrier, FaceCarrier::Plane { .. })
            && faces[fi]
                .carrier
                .same_smooth_surface(&faces[fj].carrier, scale_ref)
        {
            adj.entry(fi).or_default().push(fj);
            adj.entry(fj).or_default().push(fi);
        }
    }
    if adj.is_empty() {
        return None;
    }

    let pts: Vec<[f64; 3]> = vertices.iter().map(|v| v.point).collect();
    let mut visited = vec![false; n];
    let mut replaced = vec![false; n];
    let mut merged_by_anchor: BTreeMap<usize, Vec<ResultFace>> = BTreeMap::new();
    let mut any_merged = false;

    for seed in 0..n {
        if visited[seed] || !adj.contains_key(&seed) {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![seed];
        visited[seed] = true;
        while let Some(cur) = stack.pop() {
            comp.push(cur);
            if let Some(nbrs) = adj.get(&cur) {
                for &nb in nbrs {
                    if !visited[nb] {
                        visited[nb] = true;
                        stack.push(nb);
                    }
                }
            }
        }
        if comp.len() < 2 {
            continue;
        }
        comp.sort_unstable();
        if let Some(out_faces) = merge_planar_component(&pts, faces, &comp, scale_ref) {
            for &fi in &comp {
                replaced[fi] = true;
            }
            merged_by_anchor.insert(comp[0], out_faces);
            any_merged = true;
        }
    }

    if !any_merged {
        return None;
    }

    let mut raw_faces: Vec<ResultFace> = Vec::with_capacity(n);
    for (fi, f) in faces.iter().enumerate() {
        if replaced[fi] {
            if let Some(list) = merged_by_anchor.remove(&fi) {
                raw_faces.extend(list);
            }
        } else {
            raw_faces.push(f.clone());
        }
    }

    // Compact dropped interior vertices (such as cylinder cap center poles).
    let mut remap: Vec<usize> = vec![usize::MAX; vertices.len()];
    let mut new_verts: Vec<ResultVertex> = Vec::with_capacity(vertices.len());
    let mut new_pts: Vec<[f64; 3]> = Vec::with_capacity(vertices.len());
    for f in &mut raw_faces {
        for v in f.outer.iter_mut() {
            let old = *v;
            if remap[old] == usize::MAX {
                let ni = new_verts.len();
                remap[old] = ni;
                new_verts.push(vertices[old].clone());
                new_pts.push(vertices[old].point);
            }
            *v = remap[old];
        }
        for h in &mut f.holes {
            for v in h.iter_mut() {
                let old = *v;
                if remap[old] == usize::MAX {
                    let ni = new_verts.len();
                    remap[old] = ni;
                    new_verts.push(vertices[old].clone());
                    new_pts.push(vertices[old].point);
                }
                *v = remap[old];
            }
        }
    }

    // Build audited LeafBoundary and verify homology gate.
    let mut face_inputs: Vec<LeafFaceInput> = Vec::with_capacity(raw_faces.len());
    for f in &raw_faces {
        let (carriers, hole_carriers, net, outer_uv, hole_uvs, span_uv_domain) =
            face_input_carriers_and_net(&new_pts, &f.outer, &f.holes, &f.carrier);
        face_inputs.push(LeafFaceInput {
            loop_: f.outer.clone(),
            carriers,
            holes: f.holes.clone(),
            hole_carriers,
            net,
            outer_uv,
            hole_uvs,
            carrier_id: None,
            span_uv_domain,
        });
    }
    let bnd = LeafBoundary::from_face_inputs(new_pts, face_inputs)?;
    if !homology_passes(&bnd) {
        return None;
    }
    Some((new_verts, raw_faces, bnd))
}

fn merge_planar_component(
    pts: &[[f64; 3]],
    faces: &[ResultFace],
    comp: &[usize],
    scale_ref: f64,
) -> Option<Vec<ResultFace>> {
    let rep = &faces[comp[0]];
    let FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    } = rep.carrier
    else {
        return None;
    };

    // Collect directed half-edges and cancel opposite pairs within `comp`.
    let mut directed: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut input_area = 0.0;
    for &fi in comp {
        input_area += faces[fi].area;
        for lp in std::iter::once(&faces[fi].outer).chain(faces[fi].holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                if !directed.remove(&(b, a)) {
                    if !directed.insert((a, b)) {
                        return None;
                    }
                }
            }
        }
    }
    if directed.is_empty() {
        return None;
    }

    // Require simple manifold cycles (out-degree == 1 at every boundary vertex).
    let mut next_map: HashMap<usize, usize> = HashMap::with_capacity(directed.len());
    for &(a, b) in &directed {
        if next_map.insert(a, b).is_some() {
            return None;
        }
    }
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for &(start, _) in &directed {
        if used.contains(&start) {
            continue;
        }
        let mut cyc = Vec::new();
        let mut cur = start;
        loop {
            if !used.insert(cur) {
                break;
            }
            cyc.push(cur);
            cur = *next_map.get(&cur)?;
            if cur == start {
                break;
            }
            if cyc.len() > directed.len() + 1 {
                return None;
            }
        }
        if cur != start || cyc.len() < 3 {
            return None;
        }
        cycles.push(cyc);
    }

    // Project each cycle into the plane 2D basis and classify outer (+area) vs hole (-area).
    let proj2 = |lp: &[usize]| -> Vec<[f64; 2]> {
        lp.iter()
            .map(|&vi| {
                let rel = sub(pts[vi], origin);
                [dot(rel, u_axis), dot(rel, v_axis)]
            })
            .collect()
    };
    let area2 = |poly: &[[f64; 2]]| -> f64 {
        let m = poly.len();
        let mut s = 0.0;
        for i in 0..m {
            let a = poly[i];
            let b = poly[(i + 1) % m];
            s += a[0] * b[1] - b[0] * a[1];
        }
        0.5 * s
    };

    let min_area = (1.0e-10 * scale_ref * scale_ref).max(1.0e-24); // H-3: dimensionless area threshold
    let mut outers: Vec<(Vec<usize>, Vec<[f64; 2]>, f64)> = Vec::new();
    let mut holes: Vec<(Vec<usize>, Vec<[f64; 2]>, f64)> = Vec::new();
    for cyc in cycles {
        let p2 = proj2(&cyc);
        let a = area2(&p2);
        if a > min_area {
            outers.push((cyc, p2, a));
        } else if a < -min_area {
            holes.push((cyc, p2, a));
        } else {
            return None;
        }
    }
    if outers.is_empty() {
        return None;
    }

    // Assign each hole to the smallest enclosing outer loop.
    let mut assigned_holes: Vec<Vec<Vec<usize>>> = vec![Vec::new(); outers.len()];
    let mut total_out_area = outers.iter().map(|(_, _, a)| *a).sum::<f64>();
    for (h_cyc, h_p2, h_area) in holes {
        total_out_area += h_area;
        let test_pt = h_p2[0];
        let host = outers
            .iter()
            .enumerate()
            .filter(|(_, (_, o_p2, _))| point_in_poly_2d(test_pt, o_p2))
            .min_by(|(_, (_, _, a1)), (_, (_, _, a2))| a1.total_cmp(a2))
            .map(|(idx, _)| idx)?;
        assigned_holes[host].push(h_cyc);
    }

    let area_tol = 1.0e-4 * input_area.abs().max(1.0e-24); // H-3: dimensionless area conservation
    if (total_out_area - input_area).abs() > area_tol {
        return None;
    }

    let carrier = FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    };
    let mut out = Vec::with_capacity(outers.len());
    for (idx, ((outer, _, _), hs)) in outers.into_iter().zip(assigned_holes).enumerate() {
        let (area, centroid) = face_area_and_centroid(pts, &outer, &hs, &carrier);
        let fid = if idx == 0 {
            rep.id
        } else {
            hash_authored_face(rep.id.0, b"copl_split", idx as u64)
        };
        out.push(ResultFace {
            id: fid,
            group_id: fid,
            carrier: carrier.clone(),
            outer,
            holes: hs,
            provenance: rep.provenance,
            area,
            centroid,
        });
    }
    Some(out)
}

fn point_in_poly_2d(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let m = poly.len();
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_int {
                inside = !inside;
            }
        }
    }
    inside
}

/// Groups adjacent topological faces sharing the exact same smooth analytic surface
/// (e.g. quarter-cylinder bands) under the lowest `FaceId` in each connected component.
///
/// Two rational faces of the same source leaf that are tangent-continuous
/// across their shared edge are one smooth face (a loft side authored as
/// several spans or halves). Faces of different leaves, or without a source
/// leaf (authored blends), stay apart even when tangent.
fn assign_smooth_face_groups(
    faces: &[super::nary::LeafFace],
    vertices: &[[f64; 3]],
    carriers: &[FaceCarrier],
    face_ids: &[FaceId],
    source_leaves: &[Option<usize>],
    scale_ref: f64,
) -> Vec<FaceId> {
    let n = faces.len();
    let mut half_edge_owner: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, face) in faces.iter().enumerate() {
        for lp in face.all_loops() {
            let m = lp.len();
            for k in 0..m {
                half_edge_owner.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for (&(a, b), &fi) in &half_edge_owner {
        if a >= b {
            continue;
        }
        let Some(&fj) = half_edge_owner.get(&(b, a)) else {
            continue;
        };
        if fi == fj {
            continue;
        }
        // Only merge curved smooth analytic surfaces (cylinders/spheres/tori/cones);
        // keep distinct coplanar faces separate unless they are explicitly grouped.
        let is_curved = matches!(
            carriers[fi],
            FaceCarrier::Cylinder { .. }
                | FaceCarrier::Sphere { .. }
                | FaceCarrier::Torus { .. }
                | FaceCarrier::Cone { .. }
        );
        let same_leaf = matches!(
            (source_leaves.get(fi), source_leaves.get(fj)),
            (Some(Some(x)), Some(Some(y))) if x == y
        );
        let rational_g1 = same_leaf
            && matches!(
                (&carriers[fi], &carriers[fj]),
                (FaceCarrier::Rational { .. }, FaceCarrier::Rational { .. })
            )
            && rational_faces_tangent_at(
                vertices,
                &faces[fi],
                &faces[fj],
                &carriers[fi],
                &carriers[fj],
                &[a, b],
            );
        if rational_g1 || (is_curved && carriers[fi].same_smooth_surface(&carriers[fj], scale_ref))
        {
            let ri = find(&mut parent, fi);
            let rj = find(&mut parent, fj);
            if ri != rj {
                if face_ids[ri] < face_ids[rj] {
                    parent[rj] = ri;
                } else {
                    parent[ri] = rj;
                }
            }
        }
    }
    (0..n).map(|i| face_ids[find(&mut parent, i)]).collect()
}

/// Whether two rational faces have the same oriented unit normal at each of
/// the shared vertices `at` (cosine at least `1 - 1e-6`).
fn rational_faces_tangent_at(
    vertices: &[[f64; 3]],
    fa: &super::nary::LeafFace,
    fb: &super::nary::LeafFace,
    a: &FaceCarrier,
    b: &FaceCarrier,
    at: &[usize],
) -> bool {
    let (Some(na), Some(nb)) = (a.rational_net(), b.rational_net()) else {
        return false;
    };
    let oriented = |face: &super::nary::LeafFace,
                    net: &RationalNet,
                    vi: usize,
                    p: [f64; 3]|
     -> Option<[f64; 3]> {
        let area: f64 = {
            let uv = net.loop_uv();
            let m = uv.len();
            (0..m)
                .map(|k| uv[k][0] * uv[(k + 1) % m][1] - uv[(k + 1) % m][0] * uv[k][1])
                .sum()
        };
        if area == 0.0 || !area.is_finite() {
            return None;
        }
        let uv = if face.outer_loop().len() == net.loop_uv().len() {
            face.outer_loop()
                .iter()
                .position(|&idx| idx == vi)
                .map(|pos| net.loop_uv()[pos])
                .or_else(|| invert_point_on_net(net, p))?
        } else {
            invert_point_on_net(net, p)?
        };
        let (_, su, sv) = net.eval_jet_uv(uv)?;
        normalize(scale(cross(su, sv), area.signum()))
    };
    at.iter().all(|&v| {
        let Some(&p) = vertices.get(v) else {
            return false;
        };
        match (oriented(fa, na, v, p), oriented(fb, nb, v, p)) {
            (Some(x), Some(y)) => dot(x, y) >= 1.0 - 1.0e-6,
            _ => false,
        }
    })
}

/// Extracts logical edges from the manifold half-edge graph of `faces`.
///
/// - Internal smooth seam edges between patches of the same smooth group are
///   marked `is_artificial = true`.
/// - Contiguous chains separating the same logical face pair `(g_left, g_right)`
///   along the same line or circle are merged into ONE logical edge, with
///   disconnected surviving restrictions receiving distinct `restriction` ordinals.
fn extract_logical_edges(
    vertices: &[ResultVertex],
    faces: &[ResultFace],
    scale_ref: f64,
) -> Vec<ResultEdge> {
    let pts: Vec<[f64; 3]> = vertices.iter().map(|v| v.point).collect();
    let ref_pt = vertices_centroid(&pts);
    let inv_scale = 1.0 / scale_ref.max(MIN_EXTENT);
    let mut half_edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, face) in faces.iter().enumerate() {
        for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
            let m = lp.len();
            for k in 0..m {
                half_edges.insert((lp[k], lp[(k + 1) % m]), fi);
            }
        }
    }

    let mut by_face_pair: BTreeMap<(FaceId, FaceId), Vec<EdgeSeg>> = BTreeMap::new();
    let mut artificial_segs: Vec<EdgeSeg> = Vec::new();

    for (&(u, v), &fi) in &half_edges {
        if u >= v {
            continue;
        }
        let Some(&fj) = half_edges.get(&(v, u)) else {
            continue;
        };
        let gi = faces[fi].group_id;
        let gj = faces[fj].group_id;
        if gi == gj
            || faces[fi]
                .carrier
                .same_smooth_surface(&faces[fj].carrier, scale_ref)
        {
            artificial_segs.push(EdgeSeg {
                a: u,
                b: v,
                f_left: fi,
                f_right: fj,
            });
            continue;
        }
        // Orient segment canonically so `face_group(f_left) < face_group(f_right)`.
        let (seg, key) = if gi < gj {
            (
                EdgeSeg {
                    a: u,
                    b: v,
                    f_left: fi,
                    f_right: fj,
                },
                (gi, gj),
            )
        } else {
            (
                EdgeSeg {
                    a: v,
                    b: u,
                    f_left: fj,
                    f_right: fi,
                },
                (gj, gi),
            )
        };
        by_face_pair.entry(key).or_default().push(seg);
    }

    let mut out: Vec<ResultEdge> = Vec::new();

    for ((face_a, face_b), segs) in by_face_pair {
        // Chain directed segments (a -> b) into maximal connected paths / closed cycles.
        let chains = chain_directed_segments(&segs, vertices, faces, scale_ref);
        // Sort disconnected chains deterministically by canonical start/center coordinates
        // so `restriction` ordinals are completely deterministic.
        let mut built: Vec<([i64; 3], ResultEdge)> = Vec::with_capacity(chains.len());
        for chain_segs in chains {
            let periodic = chain_segs.len() >= 3
                && chain_segs.first().map(|s| s.a) == chain_segs.last().map(|s| s.b);
            let mut chain_verts: Vec<usize> = Vec::with_capacity(chain_segs.len() + 1);
            let mut seg_faces: Vec<(usize, usize)> = Vec::with_capacity(chain_segs.len());
            for (idx, s) in chain_segs.iter().enumerate() {
                if idx == 0 {
                    chain_verts.push(s.a);
                }
                chain_verts.push(s.b);
                seg_faces.push((s.f_left, s.f_right));
            }
            let rep_left = chain_segs[0].f_left;
            let rep_right = chain_segs[0].f_right;
            let carrier = classify_edge_carrier(
                vertices,
                &chain_verts,
                periodic,
                &faces[rep_left].carrier,
                &faces[rep_right].carrier,
                scale_ref,
            );
            let (convexity, dihedral) = compute_edge_convexity(
                vertices,
                &chain_verts,
                &faces[rep_left].carrier,
                &faces[rep_right].carrier,
            );
            let is_artificial = convexity == EdgeConvexity::Smooth
                && matches!(carrier, EdgeCarrier::Line { .. })
                && faces[rep_left]
                    .carrier
                    .same_smooth_surface(&faces[rep_right].carrier, scale_ref);
            let c = carrier.center();
            let sort_key = [
                ((c[0] - ref_pt[0]) * inv_scale * 1.0e6).round() as i64,
                ((c[1] - ref_pt[1]) * inv_scale * 1.0e6).round() as i64,
                ((c[2] - ref_pt[2]) * inv_scale * 1.0e6).round() as i64,
            ];
            let placeholder = ResultEdge {
                id: EdgeId(0),
                handle: EdgeHandle {
                    face_a,
                    face_b,
                    restriction: 0,
                    id: EdgeId(0),
                },
                face_left: rep_left,
                face_right: rep_right,
                face_group_left: face_a,
                face_group_right: face_b,
                chain: chain_verts,
                segment_faces: seg_faces,
                periodic,
                carrier,
                convexity,
                dihedral,
                is_artificial,
            };
            built.push((sort_key, placeholder));
        }
        built.sort_by_key(|(k, _)| *k);
        for (ord, (_, mut edge)) in built.into_iter().enumerate() {
            let restriction = ord as u32;
            let eid = EdgeId(hash_edge(face_a, face_b, restriction));
            edge.id = eid;
            edge.handle = EdgeHandle {
                face_a,
                face_b,
                restriction,
                id: eid,
            };
            out.push(edge);
        }
    }

    // Record artificial smooth-seam edges as non-selectable entries.
    for (idx, seg) in artificial_segs.into_iter().enumerate() {
        let pa = vertices[seg.a].point;
        let pb = vertices[seg.b].point;
        let ga = faces[seg.f_left].group_id;
        let gb = faces[seg.f_right].group_id;
        let eid = EdgeId(hash_edge(ga, gb, 0x8000_0000 | (idx as u32)));
        out.push(ResultEdge {
            id: eid,
            handle: EdgeHandle {
                face_a: ga.min(gb),
                face_b: ga.max(gb),
                restriction: 0x8000_0000 | (idx as u32),
                id: eid,
            },
            face_left: seg.f_left,
            face_right: seg.f_right,
            face_group_left: ga,
            face_group_right: gb,
            chain: vec![seg.a, seg.b],
            segment_faces: vec![(seg.f_left, seg.f_right)],
            periodic: false,
            carrier: EdgeCarrier::Line { a: pa, b: pb },
            convexity: EdgeConvexity::Smooth,
            dihedral: std::f64::consts::PI,
            is_artificial: true,
        });
    }

    out
}

/// Chains directed segments sharing `(face_a, face_b)` into maximal smooth runs
/// (splitting at corners where two non-collinear lines meet at a vertex, e.g.
/// if two faces touch at a corner).
fn chain_directed_segments<S: Copy>(
    segs: &[S],
    vertices: &[ResultVertex],
    faces: &[ResultFace],
    scale_ref: f64,
) -> Vec<Vec<S>>
where
    S: SegLike,
{
    if segs.is_empty() {
        return Vec::new();
    }
    let mut out_adj: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut in_deg: HashMap<usize, usize> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        out_adj.entry(s.start()).or_default().push(i);
        *in_deg.entry(s.end()).or_insert(0) += 1;
    }

    let mut used = vec![false; segs.len()];
    let mut chains: Vec<Vec<S>> = Vec::new();

    // Helper: decide whether two consecutive segments `prev -> next` belong to the
    // same smooth curve (always true for plane-cylinder circular rims; collinearity
    // checked for plane-plane edges).
    let can_continue = |prev: S, next: S| -> bool {
        let fl = &faces[prev.f_left()].carrier;
        let fr = &faces[prev.f_right()].carrier;
        if matches!(
            (fl, fr),
            (FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. })
        ) {
            let p0 = vertices[prev.start()].point;
            let p1 = vertices[prev.end()].point;
            let p2 = vertices[next.end()].point;
            let Some(d1) = normalize(sub(p1, p0)) else {
                return true;
            };
            let Some(d2) = normalize(sub(p2, p1)) else {
                return true;
            };
            let _ = scale_ref;
            dot(d1, d2) > 1.0 - 1.0e-5
        } else {
            true
        }
    };

    // Pass 1: start from open-chain starts (in_deg == 0 or non-smooth corner).
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        let deg_in = in_deg.get(&segs[i].start()).copied().unwrap_or(0);
        if deg_in > 0 {
            continue;
        }
        let mut chain = Vec::new();
        let mut cur = i;
        loop {
            used[cur] = true;
            chain.push(segs[cur]);
            let end_v = segs[cur].end();
            let next_opt = out_adj.get(&end_v).and_then(|list| {
                list.iter()
                    .copied()
                    .find(|&ni| !used[ni] && can_continue(segs[cur], segs[ni]))
            });
            match next_opt {
                Some(ni) => cur = ni,
                None => break,
            }
        }
        chains.push(chain);
    }

    // Pass 2: remaining segments form closed cycles (or split corners).
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        let mut chain = Vec::new();
        let mut cur = i;
        loop {
            used[cur] = true;
            chain.push(segs[cur]);
            let end_v = segs[cur].end();
            let next_opt = out_adj.get(&end_v).and_then(|list| {
                list.iter()
                    .copied()
                    .find(|&ni| !used[ni] && can_continue(segs[cur], segs[ni]))
            });
            match next_opt {
                Some(ni) => cur = ni,
                None => break,
            }
        }
        chains.push(chain);
    }

    chains
}

trait SegLike {
    fn start(&self) -> usize;
    fn end(&self) -> usize;
    fn f_left(&self) -> usize;
    fn f_right(&self) -> usize;
}

// Implement SegLike for the local Seg struct via a small module-level helper struct.
#[derive(Clone, Copy)]
struct EdgeSeg {
    a: usize,
    b: usize,
    f_left: usize,
    f_right: usize,
}

impl SegLike for EdgeSeg {
    fn start(&self) -> usize {
        self.a
    }
    fn end(&self) -> usize {
        self.b
    }
    fn f_left(&self) -> usize {
        self.f_left
    }
    fn f_right(&self) -> usize {
        self.f_right
    }
}

/// Classifies the exact geometric carrier of a logical edge chain.
fn classify_edge_carrier(
    vertices: &[ResultVertex],
    chain: &[usize],
    periodic: bool,
    f_left: &FaceCarrier,
    f_right: &FaceCarrier,
    _scale_ref: f64,
) -> EdgeCarrier {
    let pts: Vec<[f64; 3]> = chain.iter().map(|&v| vertices[v].point).collect();
    let edge_span = local_span(&pts);
    let arith = ArithmeticBound::of_coords(&pts).as_f64();
    let tol = (CARRIER_FIT_RATIO * edge_span).max(arith);

    // 1. Plane x Cylinder (or Plane x Cone / Torus) with plane perpendicular to axis -> exact Circle!
    let plane_cyl = match (f_left, f_right) {
        (
            FaceCarrier::Plane {
                origin: po,
                normal: pn,
                ..
            },
            FaceCarrier::Cylinder {
                origin: co,
                axis: ca,
                radius,
                ..
            },
        )
        | (
            FaceCarrier::Cylinder {
                origin: co,
                axis: ca,
                radius,
                ..
            },
            FaceCarrier::Plane {
                origin: po,
                normal: pn,
                ..
            },
        ) => Some((*po, *pn, *co, *ca, *radius)),
        _ => None,
    };
    if let Some((po, pn, co, ca, radius)) = plane_cyl {
        if dot(pn, ca).abs() >= 1.0 - 1.0e-6 {
            // Intersect cylinder axis with plane to get exact circle center.
            let t = dot(sub(po, co), pn) / dot(ca, pn);
            let center = add(co, scale(ca, t));
            // Verify all chain points lie on that circle.
            let on_circle = pts.iter().all(|&p| {
                let d_plane = dot(sub(p, po), pn).abs();
                let d_rad = (norm(sub(p, center)) - radius).abs();
                d_plane <= tol * 10.0 && d_rad <= tol * 10.0
            });
            if on_circle && pts.len() >= 2 {
                // Orient axis along the chain's traversal around center.
                let mut axis = ca;
                if pts.len() >= 3 {
                    let r0 = sub(pts[0], center);
                    let r1 = sub(pts[1], center);
                    if dot(cross(r0, r1), axis) < 0.0 {
                        axis = neg(axis);
                    }
                }
                return EdgeCarrier::Circle {
                    center,
                    axis,
                    radius,
                    start: pts[0],
                    end: *pts.last().unwrap_or(&pts[0]),
                    periodic,
                };
            }
        }
    }

    // 2. Check if all points are collinear -> exact Line!
    if !periodic && pts.len() >= 2 {
        let a = pts[0];
        let b = *pts.last().unwrap_or(&a);
        if let Some(dir) = normalize(sub(b, a)) {
            let collinear = pts.iter().all(|&p| {
                let rel = sub(p, a);
                let perp = sub(rel, scale(dir, dot(rel, dir)));
                norm(perp) <= tol
            });
            if collinear {
                return EdgeCarrier::Line { a, b };
            }
        }
    }

    // 3. Fallback: try exact circle fit over 3 spread points on the chain.
    if pts.len() >= 4 {
        let m = if periodic { pts.len() - 1 } else { pts.len() };
        let p0 = pts[0];
        let p1 = pts[m / 3];
        let p2 = pts[(2 * m) / 3];
        if let Some((center, mut axis, radius)) = circumcircle_3d(p0, p1, p2) {
            let on_circle = pts.iter().all(|&p| {
                let rel = sub(p, center);
                let d_plane = dot(rel, axis).abs();
                let d_rad = (norm(sub(rel, scale(axis, dot(rel, axis)))) - radius).abs();
                d_plane <= tol * 10.0 && d_rad <= tol * 10.0
            });
            if on_circle {
                let r0 = sub(pts[0], center);
                let r1 = sub(pts[1], center);
                if dot(cross(r0, r1), axis) < 0.0 {
                    axis = neg(axis);
                }
                return EdgeCarrier::Circle {
                    center,
                    axis,
                    radius,
                    start: pts[0],
                    end: *pts.last().unwrap_or(&pts[0]),
                    periodic,
                };
            }
        }
    }

    EdgeCarrier::Polyline { points: pts }
}

/// Computes local edge convexity and interior dihedral angle from the two incident
/// faces' outward normals along the directed edge `chain[0] -> chain[1]`.
///
/// Convention: `f_left` traverses `a -> b` (CCW around its outward normal `n_left`),
/// so the vector pointing INTO `f_left` is `in_left = n_left x t`.
/// `f_right` traverses `b -> a` (CCW around `n_right`), so `in_right = t x n_right`.
/// Then `dot(n_left, in_right) < 0` => convex (material turns away from `n_left`),
/// `dot(n_left, in_right) > 0` => concave (material turns into `n_left`).
fn compute_edge_convexity(
    vertices: &[ResultVertex],
    chain: &[usize],
    f_left: &FaceCarrier,
    f_right: &FaceCarrier,
) -> (EdgeConvexity, f64) {
    if chain.len() < 2 {
        return (EdgeConvexity::Unknown, std::f64::consts::PI);
    }
    let pa = vertices[chain[0]].point;
    let pb = vertices[chain[1]].point;
    let mid = scale(add(pa, pb), 0.5);
    let Some(t) = normalize(sub(pb, pa)) else {
        return (EdgeConvexity::Unknown, std::f64::consts::PI);
    };
    let (Some(n_left), Some(n_right)) = (
        f_left.outward_normal_at(mid),
        f_right.outward_normal_at(mid),
    ) else {
        return (EdgeConvexity::Unknown, std::f64::consts::PI);
    };
    let cos_turn = dot(n_left, n_right).clamp(-1.0, 1.0);
    let turn = cos_turn.acos(); // exterior turn angle in [0, pi]
    if turn < 1.0e-5 {
        return (EdgeConvexity::Smooth, std::f64::consts::PI);
    }
    let in_right = cross(t, n_right);
    let sign = dot(n_left, in_right);
    if sign < -1.0e-7 {
        // Convex: interior dihedral angle = pi - turn < pi.
        (EdgeConvexity::Convex, std::f64::consts::PI - turn)
    } else if sign > 1.0e-7 {
        // Concave: interior dihedral angle = pi + turn > pi.
        (EdgeConvexity::Concave, std::f64::consts::PI + turn)
    } else {
        (EdgeConvexity::Smooth, std::f64::consts::PI)
    }
}

fn face_area_and_centroid(
    vertices: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    carrier: &FaceCarrier,
) -> (f64, [f64; 3]) {
    // Fast area estimate for ResultFace sorting/weighting (exact volume & area
    // queries use `exact_volume_and_area`, which integrates rational nets via
    // Green's theorem on demand). Avoids running O(N * spans * 64) quadrature
    // on every face during ResultTable construction.
    if let Some(net) = carrier.rational_net() {
        if holes.is_empty() && net.loop_uv().len() == outer.len() && outer.len() <= 8 {
            let poly = net.loop_uv();
            let tris = triangulate_2d_polygon(poly);
            let mut area = 0.0;
            for [i, j, k] in tris {
                let (_, a) = net_tri_rule(net, poly[i], poly[j], poly[k], [0.0; 3]);
                area += a;
            }
            let centroid = net
                .eval_uv([0.5, 0.5])
                .unwrap_or_else(|| loop_centroid(vertices, outer));
            return (area, centroid);
        }
    }
    let outer_n = loop_newell(vertices, outer);
    let area = if let Some(n_hat) = normalize(outer_n) {
        let mut a = 0.5 * dot(outer_n, n_hat);
        for h in holes {
            a += 0.5 * dot(loop_newell(vertices, h), n_hat);
        }
        a.abs()
    } else {
        0.0
    };
    let centroid = carrier
        .rational_net()
        .and_then(|net| net.eval_uv([0.5, 0.5]))
        .unwrap_or_else(|| loop_centroid(vertices, outer));
    (area, centroid)
}

fn loop_centroid(vertices: &[[f64; 3]], lp: &[usize]) -> [f64; 3] {
    if lp.is_empty() {
        return [0.0; 3];
    }
    let s = lp.iter().fold([0.0; 3], |acc, &vi| add(acc, vertices[vi]));
    scale(s, 1.0 / lp.len() as f64)
}

fn loop_newell(vertices: &[[f64; 3]], lp: &[usize]) -> [f64; 3] {
    let Some(&p0) = lp.first().and_then(|&vi| vertices.get(vi)) else {
        return [0.0; 3];
    };
    let mut n = [0.0; 3];
    let m = lp.len();
    for i in 0..m {
        let a = sub(vertices[lp[i]], p0);
        let b = sub(vertices[lp[(i + 1) % m]], p0);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Whether a face without holes has zero width to rounding: a 2-gon/chord or
/// twice its area over its perimeter within the exact band of the model's
/// coordinates (for curved faces, also verifying any rational net stays within
/// the exact band of the boundary chord).
pub(crate) fn is_vanishing_face(pool: &[[f64; 3]], face: &FacePatchSpec) -> bool {
    vanishing_width(pool, face).is_some()
}

/// The width of a vanishing face (see [`is_vanishing_face`]), `None` when the
/// face has holes, is a non-planar analytic carrier without a rational net, or
/// exceeds the exact band (including curved net control hulls).
fn vanishing_width(pool: &[[f64; 3]], face: &FacePatchSpec) -> Option<f64> {
    if !face.holes.is_empty() {
        return None;
    }
    let tau = super::incidence::exact_at(pool);
    let point = |v: usize| pool.get(v).copied();
    let count = face.outer.len();

    let net_within_chord = |net: &RationalNet| -> Option<bool> {
        if count == 0 {
            return Some(true);
        }
        if count == 1 {
            let p0 = point(face.outer[0])?;
            return Some(net.points().iter().all(|&q| norm(sub(q, p0)) <= 2.0 * tau));
        }
        for &q in net.points() {
            let mut min_d = f64::INFINITY;
            for k in 0..count {
                let (a, b) = (point(face.outer[k])?, point(face.outer[(k + 1) % count])?);
                let ab = sub(b, a);
                let l2 = dot(ab, ab);
                let t = if l2 > 0.0 {
                    (dot(sub(q, a), ab) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let proj = add(a, scale(ab, t));
                min_d = min_d.min(norm(sub(q, proj)));
            }
            if min_d > 2.0 * tau {
                return Some(false);
            }
        }
        Some(true)
    };

    match &face.carrier {
        FaceCarrier::Plane { u_axis, v_axis, .. } => {
            if count < 3 {
                return Some(0.0);
            }
            let p0 = point(face.outer[0])?;
            let mut doubled_area = 0.0f64;
            let mut perimeter = 0.0f64;
            for k in 0..count {
                let (a, b) = (point(face.outer[k])?, point(face.outer[(k + 1) % count])?);
                let project = |p: [f64; 3]| {
                    let rel = [p[0] - p0[0], p[1] - p0[1], p[2] - p0[2]];
                    [
                        rel[0] * u_axis[0] + rel[1] * u_axis[1] + rel[2] * u_axis[2],
                        rel[0] * v_axis[0] + rel[1] * v_axis[1] + rel[2] * v_axis[2],
                    ]
                };
                let (pa, pb) = (project(a), project(b));
                doubled_area += pa[0] * pb[1] - pb[0] * pa[1];
                perimeter += norm(sub(b, a));
            }
            let width = if perimeter > 0.0 {
                doubled_area.abs() / perimeter
            } else {
                0.0
            };
            (width <= tau).then_some(width)
        }
        other => {
            let net = other.rational_net()?;
            if count < 3 {
                return net_within_chord(net)?.then_some(0.0);
            }
            let p0 = point(face.outer[0])?;
            let mut n = [0.0f64; 3];
            let mut perimeter = 0.0f64;
            for k in 0..count {
                let (a, b) = (point(face.outer[k])?, point(face.outer[(k + 1) % count])?);
                let qa = sub(a, p0);
                let qb = sub(b, p0);
                n[0] += qa[1] * qb[2] - qa[2] * qb[1];
                n[1] += qa[2] * qb[0] - qa[0] * qb[2];
                n[2] += qa[0] * qb[1] - qa[1] * qb[0];
                perimeter += norm(sub(b, a));
            }
            let width = if perimeter > 0.0 {
                norm(n) / perimeter
            } else {
                0.0
            };
            if width > tau {
                return None;
            }
            net_within_chord(net)?.then_some(width)
        }
    }
}

fn weld_root(parent: &BTreeMap<usize, usize>, v: usize) -> usize {
    let mut r = v;
    while let Some(&p) = parent.get(&r) {
        if p == r {
            break;
        }
        r = p;
    }
    r
}

fn weld_loop(
    lp: &[usize],
    parent: &BTreeMap<usize, usize>,
    edge_splits: &BTreeMap<(usize, usize), Vec<usize>>,
) -> Vec<usize> {
    let mut expanded: Vec<usize> = Vec::with_capacity(lp.len() + 2);
    if !edge_splits.is_empty() && lp.len() >= 2 {
        let count = lp.len();
        for k in 0..count {
            let (a, b) = (lp[k], lp[(k + 1) % count]);
            expanded.push(a);
            if let Some(mids) = edge_splits.get(&(a.min(b), a.max(b))) {
                if a < b {
                    expanded.extend(mids.iter().copied());
                } else {
                    expanded.extend(mids.iter().rev().copied());
                }
            }
        }
    } else {
        expanded.extend_from_slice(lp);
    }

    let mut out: Vec<usize> = Vec::with_capacity(expanded.len());
    for &v in &expanded {
        let w = weld_root(parent, v);
        if out.last() != Some(&w) {
            out.push(w);
        }
    }
    // Remove adjacent duplicates and a-b-a back-and-forth spikes until fixed point.
    let mut changed = true;
    while changed && out.len() >= 2 {
        changed = false;
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
            changed = true;
        }
        let mut i = 0;
        while i < out.len() && out.len() >= 3 {
            let prev = if i == 0 { out.len() - 1 } else { i - 1 };
            let next = (i + 1) % out.len();
            if out[prev] == out[next] {
                out.remove(i);
                changed = true;
                break;
            }
            i += 1;
        }
    }
    out
}

fn apply_vertex_weld(
    mut face: FacePatchSpec,
    parent: &BTreeMap<usize, usize>,
    edge_splits: &BTreeMap<(usize, usize), Vec<usize>>,
) -> Option<FacePatchSpec> {
    let orig_holes = face.holes.len();
    face.outer = weld_loop(&face.outer, parent, edge_splits);
    face.holes = face
        .holes
        .iter()
        .map(|h| weld_loop(h, parent, edge_splits))
        .filter(|h| h.len() >= 3)
        .collect();
    if face.holes.len() < orig_holes {
        super::witness::event("blend", "vanishing_hole_collapsed"); // @witness(blend.vanishing_hole_collapsed)
    }
    if face.outer.len() < 3 {
        super::witness::event("blend", "vanishing_secondary_face"); // @witness(blend.vanishing_secondary_face)
        return None;
    }
    Some(face)
}

/// Every face a rewrite publishes with zero width (a fillet as wide as its
/// face) vanishes: its two long sides are one line, and the faces on either
/// side meet there. It is dropped and its coincident vertices (and mid-edge
/// T-junctions) are welded across all published faces (both new and
/// surviving), graded snapped within the exact band.
fn collapse_vanishing_faces(
    pool: &[[f64; 3]],
    faces: Vec<FacePatchSpec>,
) -> (
    Vec<FacePatchSpec>,
    BTreeMap<usize, usize>,
    BTreeMap<(usize, usize), Vec<usize>>,
) {
    let tau = super::incidence::exact_at(pool);
    let mut collapsed: Vec<Vec<usize>> = Vec::new();
    let mut kept: Vec<FacePatchSpec> = Vec::with_capacity(faces.len());
    for face in faces {
        match vanishing_width(pool, &face) {
            Some(width) => {
                super::dlog::record("blend", "vanishing_face")
                    .outcome("snapped")
                    .gap(width, "exact", tau)
                    .text(|| format!("face {:?} trimmed to width {width:.3e}", face.id))
                    .emit();
                super::witness::event("blend", "vanishing_face"); // @witness(blend.vanishing_face)
                collapsed.push(face.outer);
            }
            None => kept.push(face),
        }
    }
    if collapsed.is_empty() {
        return (kept, BTreeMap::new(), BTreeMap::new());
    }
    let mut parent: BTreeMap<usize, usize> = BTreeMap::new();
    let gap = |a: usize, b: usize| match (pool.get(a), pool.get(b)) {
        (Some(p), Some(q)) => norm(sub(*p, *q)),
        _ => f64::INFINITY,
    };
    for lp in &collapsed {
        for (i, &a) in lp.iter().enumerate() {
            for &b in &lp[i + 1..] {
                if a != b && gap(a, b) <= 2.0 * tau {
                    let (ra, rb) = (weld_root(&parent, a), weld_root(&parent, b));
                    if ra != rb {
                        parent.insert(ra.max(rb), ra.min(rb));
                    }
                }
            }
        }
    }
    // Also detect any vertex `v` of a vanishing face lying strictly on the
    // interior of another edge `(c, d)` of that vanishing face so opposite
    // surviving faces split `(c, d)` at `v` instead of leaving an open edge.
    let mut split_map: BTreeMap<(usize, usize), Vec<(f64, usize)>> = BTreeMap::new();
    for lp in &collapsed {
        let n = lp.len();
        if n < 3 {
            continue;
        }
        for k in 0..n {
            let c = lp[k];
            let d = lp[(k + 1) % n];
            let (lo, hi) = (c.min(d), c.max(d));
            if lo == hi || weld_root(&parent, lo) == weld_root(&parent, hi) {
                continue;
            }
            let (Some(p_lo), Some(p_hi)) = (pool.get(lo).copied(), pool.get(hi).copied()) else {
                continue;
            };
            let dir = sub(p_hi, p_lo);
            let len2 = dot(dir, dir);
            if !(len2 > 0.0) {
                continue;
            }
            let len = len2.sqrt();
            let margin = (2.0 * tau / len).clamp(1.0e-12, 0.25); // H-3: dimensionless parameter margin
            for &v in lp {
                let rv = weld_root(&parent, v);
                if rv == weld_root(&parent, lo) || rv == weld_root(&parent, hi) {
                    continue;
                }
                let Some(pv) = pool.get(v).copied() else {
                    continue;
                };
                let r = sub(pv, p_lo);
                let t = dot(r, dir) / len2;
                if t > margin && t < 1.0 - margin {
                    let perp = norm(sub(r, scale(dir, t)));
                    if perp <= 2.0 * tau {
                        split_map.entry((lo, hi)).or_default().push((t, rv));
                    }
                }
            }
        }
    }
    let mut edge_splits: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (edge, mut hits) in split_map {
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut chain: Vec<usize> = Vec::with_capacity(hits.len());
        for (_, v) in hits {
            if chain.last() != Some(&v) && !chain.contains(&v) {
                chain.push(v);
            }
        }
        if !chain.is_empty() {
            edge_splits.insert(edge, chain);
        }
    }
    let welded = kept
        .into_iter()
        .filter_map(|face| apply_vertex_weld(face, &parent, &edge_splits))
        .collect();
    (welded, parent, edge_splits)
}

pub(crate) fn plane_basis(normal: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let helper = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(normal, helper)).unwrap_or([1.0, 0.0, 0.0]);
    let v = cross(normal, u);
    (u, v)
}

fn circumcircle_3d(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<([f64; 3], [f64; 3], f64)> {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let cr = cross(ab, ac);
    let cr2 = dot(cr, cr);
    let ab2 = dot(ab, ab);
    let ac2 = dot(ac, ac);
    let sin2_tol = 1.0e-16 * ab2 * ac2; // H-3: dimensionless sin^2 collinearity guard
    if !(ab2 > 0.0 && ac2 > 0.0) || cr2 <= sin2_tol {
        return None;
    }
    let num = add(scale(cross(cr, ab), ac2), scale(cross(ac, cr), ab2));
    let offset = scale(num, 1.0 / (2.0 * cr2));
    let center = add(a, offset);
    let axis = normalize(cr)?;
    let radius = norm(offset);
    Some((center, axis, radius))
}

fn closest_points_on_lines(
    p0: [f64; 3],
    d0: [f64; 3],
    p1: [f64; 3],
    d1: [f64; 3],
) -> Option<([f64; 3], [f64; 3])> {
    let w0 = sub(p0, p1);
    let a = dot(d0, d0);
    let b = dot(d0, d1);
    let c = dot(d1, d1);
    let d = dot(d0, w0);
    let e = dot(d1, w0);
    let denom = a * c - b * b;
    if denom.abs() < 1.0e-18 {
        return None;
    }
    let s = (b * e - c * d) / denom;
    let t = (a * e - b * d) / denom;
    Some((add(p0, scale(d0, s)), add(p1, scale(d1, t))))
}

fn fnv1a_step(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn hash_vertex(rev: u64, ord: u64, p: [f64; 3]) -> u64 {
    let mut h = fnv1a_step(FNV_OFFSET, b"rvtx");
    h = fnv1a_step(h, &rev.to_le_bytes());
    h = fnv1a_step(h, &ord.to_le_bytes());
    for c in p {
        h = fnv1a_step(h, &((c * 1.0e6).round() as i64).to_le_bytes());
    }
    h
}

fn hash_face_provenance(leaf_witness: u64, src_face: u32, ord: u32) -> u64 {
    let mut h = fnv1a_step(FNV_OFFSET, b"rfac");
    h = fnv1a_step(h, &leaf_witness.to_le_bytes());
    h = fnv1a_step(h, &src_face.to_le_bytes());
    h = fnv1a_step(h, &ord.to_le_bytes());
    h
}

fn hash_face_geometry(slot: u64, verts: &[[f64; 3]], lp: &[usize]) -> u64 {
    let mut h = fnv1a_step(FNV_OFFSET, b"rfag");
    h = fnv1a_step(h, &slot.to_le_bytes());
    for &vi in lp {
        for c in verts[vi] {
            h = fnv1a_step(h, &((c * 1.0e6).round() as i64).to_le_bytes());
        }
    }
    h
}

pub(crate) fn hash_edge(face_a: FaceId, face_b: FaceId, restriction: u32) -> u64 {
    let mut h = fnv1a_step(FNV_OFFSET, b"redg");
    h = fnv1a_step(h, &face_a.0.to_le_bytes());
    h = fnv1a_step(h, &face_b.0.to_le_bytes());
    h = fnv1a_step(h, &restriction.to_le_bytes());
    h
}

pub(crate) fn hash_authored_face(parent_rev: u64, tag: &[u8], key: u64) -> FaceId {
    let mut h = fnv1a_step(FNV_OFFSET, b"rwfc");
    h = fnv1a_step(h, &parent_rev.to_le_bytes());
    h = fnv1a_step(h, tag);
    h = fnv1a_step(h, &key.to_le_bytes());
    FaceId(h)
}

fn compute_revision_hash(step: u64, faces: &[ResultFace], edges: &[ResultEdge]) -> u64 {
    let mut h = fnv1a_step(FNV_OFFSET, b"rtbl");
    h = fnv1a_step(h, &step.to_le_bytes());
    h = fnv1a_step(h, &(faces.len() as u64).to_le_bytes());
    for f in faces {
        h = fnv1a_step(h, &f.id.0.to_le_bytes());
    }
    h = fnv1a_step(h, &(edges.len() as u64).to_le_bytes());
    for e in edges {
        h = fnv1a_step(h, &e.id.0.to_le_bytes());
    }
    h
}

pub(crate) fn table_refusal(detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

#[inline]
pub(crate) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub(crate) fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub(crate) fn neg(a: [f64; 3]) -> [f64; 3] {
    [-a[0], -a[1], -a[2]]
}

#[inline]
pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub(crate) fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

#[inline]
pub(crate) fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d)
}

#[inline]
pub(crate) fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = norm(a);
    (l > 1.0e-15 && l.is_finite()).then_some(scale(a, 1.0 / l))
}

#[inline]
fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    a[0] * (b[1] * c[2] - b[2] * c[1])
        + a[1] * (b[2] * c[0] - b[0] * c[2])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

/// Result of analyzing vertex links and splitting certified multi-cycle pinch
/// vertices into one vertex per oriented simple cycle (manifold umbrella).
pub(crate) struct UnpinchedComplex {
    /// Original vertex index for each unpinched vertex `0..len()`.
    pub unpinched_vertices: Vec<usize>,
    /// Number of unpinched vertices incident to at least one non-degenerate edge.
    pub active_unpinched_vertices: usize,
    /// Extra umbrellas beyond 1 across all used vertices (`sum_v (k_v - 1)`).
    pub pinch_vertices: usize,
    /// Count of vertices whose link graph `Lk(v)` is NOT a disjoint union of
    /// oriented simple cycles (e.g., open fan, branching edge of degree > 2,
    /// orientation conflict, or 2-gon self-loop).
    pub irregular_vertex_links: usize,
    /// Unpinched vertex index for each `face_loops[fi][li][pos]`.
    pub corner_vertex: Vec<Vec<Vec<usize>>>,
}

/// Analyzes the link graph `Lk(v)` of every vertex and splits each vertex into
/// one vertex per edge-connected umbrella (cycle component).
///
/// In a consistently oriented closed 2-manifold (possibly with 0-dimensional
/// vertex pinches), each corner `(prev -> v -> next)` contributes one directed
/// arc `{v, prev} -> {v, next}` in `Lk(v)`. Every incident edge `{v, u}` must
/// have `in_deg == 1` and `out_deg == 1`, and no corner may form a 1-cycle
/// (`prev == next`), so `Lk(v)` decomposes uniquely into `k_v >= 1` disjoint
/// oriented simple cycles. Any vertex violating this is counted in
/// `irregular_vertex_links`.
pub(crate) fn unpinch_vertex_umbrellas(face_loops: &[Vec<&[usize]>]) -> UnpinchedComplex {
    let mut corner_orig_v: Vec<usize> = Vec::new();
    let mut corner_ids: Vec<Vec<Vec<usize>>> = Vec::with_capacity(face_loops.len());
    let mut edge_owner: BTreeMap<(usize, (usize, usize)), usize> = BTreeMap::new();
    // Per-(vertex, incident_edge) directed link degrees: (in_deg, out_deg) where
    // corner `prev -> v -> next` contributes arc `{v, prev} -> {v, next}`
    // (out_deg += 1 on `{v, prev}`, in_deg += 1 on `{v, next}`).
    let mut link_deg: BTreeMap<(usize, (usize, usize)), (usize, usize)> = BTreeMap::new();
    let mut irregular_verts: BTreeSet<usize> = BTreeSet::new();
    let mut parent: Vec<usize> = Vec::new();
    let find = |parent: &mut [usize], mut x: usize| -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    };
    let union = |parent: &mut [usize], a: usize, b: usize| {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    };
    let mut used_orig: BTreeSet<usize> = BTreeSet::new();
    for loops in face_loops {
        let mut face_cids: Vec<Vec<usize>> = Vec::with_capacity(loops.len());
        for lp in loops {
            let n = lp.len();
            let mut lp_cids: Vec<usize> = Vec::with_capacity(n);
            if n < 2 {
                for &v in *lp {
                    let cid = corner_orig_v.len();
                    corner_orig_v.push(v);
                    parent.push(cid);
                    lp_cids.push(cid);
                    irregular_verts.insert(v);
                }
                face_cids.push(lp_cids);
                continue;
            }
            for pos in 0..n {
                let v = lp[pos];
                let cid = corner_orig_v.len();
                corner_orig_v.push(v);
                parent.push(cid);
                lp_cids.push(cid);
                let prev = lp[(pos + n - 1) % n];
                let next = lp[(pos + 1) % n];
                if prev != v && next != v && prev == next {
                    // 2-gon self-loop in Lk(v)
                    irregular_verts.insert(v);
                }
                if prev != v {
                    used_orig.insert(v);
                    let ekey = (v.min(prev), v.max(prev));
                    link_deg.entry((v, ekey)).or_insert((0, 0)).1 += 1;
                    if let Some(&other) = edge_owner.get(&(v, ekey)) {
                        union(&mut parent, cid, other);
                    } else {
                        edge_owner.insert((v, ekey), cid);
                    }
                }
                if next != v {
                    used_orig.insert(v);
                    let ekey = (v.min(next), v.max(next));
                    link_deg.entry((v, ekey)).or_insert((0, 0)).0 += 1;
                    if let Some(&other) = edge_owner.get(&(v, ekey)) {
                        union(&mut parent, cid, other);
                    } else {
                        edge_owner.insert((v, ekey), cid);
                    }
                }
            }
            face_cids.push(lp_cids);
        }
        corner_ids.push(face_cids);
    }
    for (&(v, _ekey), &(in_deg, out_deg)) in &link_deg {
        if in_deg != 1 || out_deg != 1 {
            irregular_verts.insert(v);
        }
    }
    let mut root_to_new: BTreeMap<usize, usize> = BTreeMap::new();
    let mut unpinched_vertices: Vec<usize> = Vec::new();
    let mut corner_vertex: Vec<Vec<Vec<usize>>> = Vec::with_capacity(corner_ids.len());
    for face_cids in &corner_ids {
        let mut face_out: Vec<Vec<usize>> = Vec::with_capacity(face_cids.len());
        for lp_cids in face_cids {
            let mut lp_out: Vec<usize> = Vec::with_capacity(lp_cids.len());
            for &cid in lp_cids {
                let r = find(&mut parent, cid);
                let new_v = *root_to_new.entry(r).or_insert_with(|| {
                    let idx = unpinched_vertices.len();
                    unpinched_vertices.push(corner_orig_v[cid]);
                    idx
                });
                lp_out.push(new_v);
            }
            face_out.push(lp_out);
        }
        corner_vertex.push(face_out);
    }
    let active_unpinched_vertices = unpinched_vertices
        .iter()
        .filter(|v| used_orig.contains(v))
        .count();
    let pinch_vertices = active_unpinched_vertices.saturating_sub(used_orig.len());
    UnpinchedComplex {
        unpinched_vertices,
        active_unpinched_vertices,
        pinch_vertices,
        irregular_vertex_links: irregular_verts.len(),
        corner_vertex,
    }
}

#[cfg(test)]
mod topology_summary_tests {
    use super::*;
    use crate::boolean::nary::CarrierClass;

    pub(super) fn make_boundary(vertices: Vec<[f64; 3]>, faces: Vec<Vec<usize>>) -> LeafBoundary {
        let parts: Vec<(Vec<usize>, Vec<CarrierClass>)> = faces
            .into_iter()
            .map(|loop_| {
                let carriers = vec![CarrierClass::Line; loop_.len()];
                (loop_, carriers)
            })
            .collect();
        LeafBoundary::from_parts(vertices, parts).expect("valid boundary")
    }

    pub(super) fn make_table(vertices: Vec<[f64; 3]>, faces: Vec<Vec<usize>>) -> ResultTable {
        let boundary = make_boundary(vertices, faces);
        let prov: Vec<FaceProvenance> = (0..boundary.faces().len())
            .map(|i| FaceProvenance::new(i as u32, 0, i as u32))
            .collect();
        ResultTable::from_assembly(None, &boundary, &prov)
    }

    pub(super) fn box_faces(o: usize) -> Vec<Vec<usize>> {
        // Outward-oriented cube with vertices o..o+8:
        // bottom (z=0): 0,1,2,3; top (z=1): 4,5,6,7
        vec![
            vec![o, o + 3, o + 2, o + 1],     // -z
            vec![o + 4, o + 5, o + 6, o + 7], // +z
            vec![o, o + 1, o + 5, o + 4],     // -y
            vec![o + 2, o + 3, o + 7, o + 6], // +y
            vec![o, o + 4, o + 7, o + 3],     // -x
            vec![o + 1, o + 2, o + 6, o + 5], // +x
        ]
    }

    pub(super) fn box_verts(x0: f64, y0: f64, z0: f64, s: f64) -> Vec<[f64; 3]> {
        vec![
            [x0, y0, z0],
            [x0 + s, y0, z0],
            [x0 + s, y0 + s, z0],
            [x0, y0 + s, z0],
            [x0, y0, z0 + s],
            [x0 + s, y0, z0 + s],
            [x0 + s, y0 + s, z0 + s],
            [x0, y0 + s, z0 + s],
        ]
    }

    #[test]
    fn topology_summary_disjoint_two_boxes_has_chi_4() {
        let mut verts = box_verts(0.0, 0.0, 0.0, 1.0);
        verts.extend(box_verts(5.0, 0.0, 0.0, 1.0));
        let mut faces = box_faces(0);
        faces.extend(box_faces(8));
        let table = make_table(verts, faces);
        let topo = table.topology_summary();
        assert_eq!(topo.shells, 2);
        assert_eq!(topo.components, 2);
        assert_eq!(topo.euler_characteristic, 4);
        assert_eq!(topo.normalized_euler_characteristic, 4);
        assert_eq!(topo.open_edges, 0);
        assert_eq!(topo.nonmanifold_edges, 0);
        assert_eq!(topo.pinch_vertices, 0);
        assert_eq!(topo.irregular_vertex_links, 0);
    }

    #[test]
    fn topology_summary_vertex_touching_two_boxes_reports_pinch_and_both_chis() {
        // Box B shares vertex 6 = [1, 1, 1] with Box A.
        let mut verts = box_verts(0.0, 0.0, 0.0, 1.0);
        let b_verts = box_verts(1.0, 1.0, 1.0, 1.0);
        verts.extend_from_slice(&b_verts[1..]); // indices 8..15 correspond to b_verts[1..8]
        let remap = |i: usize| if i == 0 { 6 } else { 7 + i };
        let mut faces = box_faces(0);
        for f in box_faces(0) {
            faces.push(f.into_iter().map(remap).collect());
        }
        let table = make_table(verts, faces);
        let topo = table.topology_summary();
        assert_eq!(topo.shells, 2);
        assert_eq!(topo.components, 1);
        assert_eq!(topo.euler_characteristic, 3);
        assert_eq!(topo.normalized_euler_characteristic, 4);
        assert_eq!(topo.open_edges, 0);
        assert_eq!(topo.nonmanifold_edges, 0);
        assert_eq!(topo.pinch_vertices, 1);
        assert_eq!(topo.irregular_vertex_links, 0);
        assert_eq!(
            topo.euler_characteristic,
            topo.normalized_euler_characteristic - topo.pinch_vertices as i64
        );
    }

    #[test]
    fn topology_summary_single_shell_pinched_sphere_has_chi_1_norm_2_and_pinch_1() {
        // A 2-band prism (chi=2) with its north and south apexes identified into
        // one vertex (S^2 / {N ~ S}, single connected shell with 1 pinch vertex).
        let verts = vec![
            [0.0, 0.0, 0.0],   // 0: shared pinch vertex (north & south pole)
            [1.0, 0.0, -1.0],  // 1
            [0.0, 1.0, -1.0],  // 2
            [-1.0, 0.0, -1.0], // 3
            [0.0, -1.0, -1.0], // 4
            [1.0, 0.0, 1.0],   // 5
            [0.0, 1.0, 1.0],   // 6
            [-1.0, 0.0, 1.0],  // 7
            [0.0, -1.0, 1.0],  // 8
        ];
        let faces = vec![
            // 4 side quads connecting lower ring (1..4) to upper ring (5..8)
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 4, 8, 7],
            vec![4, 1, 5, 8],
            // 4 upper triangles meeting at apex 0
            vec![5, 6, 0],
            vec![6, 7, 0],
            vec![7, 8, 0],
            vec![8, 5, 0],
            // 4 lower triangles meeting at apex 0
            vec![2, 1, 0],
            vec![3, 2, 0],
            vec![4, 3, 0],
            vec![1, 4, 0],
        ];
        let table = make_table(verts, faces);
        let topo = table.topology_summary();
        assert_eq!(topo.shells, 1);
        assert_eq!(topo.components, 1);
        assert_eq!(topo.euler_characteristic, 1);
        assert_eq!(topo.normalized_euler_characteristic, 2);
        assert_eq!(topo.open_edges, 0);
        assert_eq!(topo.nonmanifold_edges, 0);
        assert_eq!(topo.pinch_vertices, 1);
        assert_eq!(topo.irregular_vertex_links, 0);
        assert!(
            homology_passes(table.boundary()),
            "single-shell pinched sphere with disjoint-cycle link must pass homology gate"
        );
    }

    #[test]
    fn unpinch_detects_open_and_edge_pinched_irregular_vertex_links() {
        // 1. Open box (missing +x face): the 4 open-boundary vertices have
        //    non-closed links (in_deg != 1 or out_deg != 1).
        let mut open_faces = box_faces(0);
        open_faces.pop();
        let open_refs: Vec<Vec<&[usize]>> = open_faces.iter().map(|f| vec![f.as_slice()]).collect();
        let open_unpinched = unpinch_vertex_umbrellas(&open_refs);
        assert_eq!(open_unpinched.irregular_vertex_links, 4);

        // 2. Two boxes sharing an edge (vertices 1 and 5): those 2 vertices
        //    have non-manifold vertex links (in_deg == 2 / out_deg == 2 on the
        //    shared edge neighbor), so unpinch flags both as irregular.
        let remap = |i: usize| match i {
            0 => 1,
            4 => 5,
            other => 8 + other,
        };
        let mut edge_pinched = box_faces(0);
        for f in box_faces(0) {
            edge_pinched.push(f.into_iter().map(remap).collect());
        }
        let edge_refs: Vec<Vec<&[usize]>> =
            edge_pinched.iter().map(|f| vec![f.as_slice()]).collect();
        let edge_unpinched = unpinch_vertex_umbrellas(&edge_refs);
        assert_eq!(edge_unpinched.irregular_vertex_links, 2);
    }

    #[test]
    fn vanishing_face_prunes_2gon_with_mid_edge_t_junction_and_curved_check() {
        let mut verts = box_verts(0.0, 0.0, 0.0, 2.0);
        // Add midpoint vertex 8 = [1.0, 0.0, 2.0] on top-front edge (4, 5).
        verts.push([1.0, 0.0, 2.0]);
        let table = make_table(verts.clone(), box_faces(0));

        // 2-gon face must be detected as vanishing; curved net bowing out must NOT.
        let two_gon = FacePatchSpec {
            id: FaceId(900),
            group_id: FaceId(900),
            carrier: FaceCarrier::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            },
            outer: vec![4, 5],
            holes: Vec::new(),
            provenance: None,
        };
        assert!(is_vanishing_face(&verts, &two_gon));

        let bowed_net = RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                [0.0, 0.0, 2.0],
                [2.0, 0.0, 2.0],
                [0.0, 0.0, 2.5],
                [2.0, 0.0, 2.5],
            ],
            vec![1.0; 4],
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 0.0], [1.0, 0.0]],
        )
        .expect("valid net");
        let curved_non_vanishing = FacePatchSpec {
            id: FaceId(901),
            group_id: FaceId(901),
            carrier: FaceCarrier::Rational {
                net: bowed_net.clone(),
            },
            outer: vec![4, 5, 5, 4],
            holes: Vec::new(),
            provenance: None,
        };
        assert!(!is_vanishing_face(&verts, &curved_non_vanishing));

        // Curved 2-gon (len == 2) with bowed RationalNet or netless Cylinder MUST NOT be vanishing!
        let curved_2gon = FacePatchSpec {
            id: FaceId(903),
            group_id: FaceId(903),
            carrier: FaceCarrier::Rational { net: bowed_net },
            outer: vec![4, 5],
            holes: Vec::new(),
            provenance: None,
        };
        assert!(!is_vanishing_face(&verts, &curved_2gon));
        let cyl_netless_2gon = FacePatchSpec {
            id: FaceId(904),
            group_id: FaceId(904),
            carrier: FaceCarrier::Cylinder {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 1.0,
                outward_radial: true,
                net: None,
            },
            outer: vec![4, 5],
            holes: Vec::new(),
            provenance: None,
        };
        assert!(!is_vanishing_face(&verts, &cyl_netless_2gon));

        // Replace top face (idx 1) and front face (idx 2) with:
        // - top face split at vertex 8: [4, 8, 5, 6, 7]
        // - a zero-width planar strip [4, 5, 4, 8] between them (with mid-edge 8 on 4->5!)
        // - front face unchanged [0, 1, 5, 4]
        let removed: BTreeSet<usize> = [1usize, 2].into_iter().collect();
        let top_spec = FacePatchSpec {
            id: table.faces()[1].id,
            group_id: table.faces()[1].group_id,
            carrier: table.faces()[1].carrier.clone(),
            outer: vec![4, 8, 5, 6, 7],
            holes: Vec::new(),
            provenance: None,
        };
        let front_spec = FacePatchSpec {
            id: table.faces()[2].id,
            group_id: table.faces()[2].group_id,
            carrier: table.faces()[2].carrier.clone(),
            outer: vec![0, 1, 5, 4],
            holes: Vec::new(),
            provenance: None,
        };
        let vanishing_strip = FacePatchSpec {
            id: FaceId(902),
            group_id: FaceId(902),
            carrier: table.faces()[1].carrier.clone(),
            outer: vec![4, 5, 4, 8],
            holes: Vec::new(),
            provenance: None,
        };
        let updated = table
            .replace_faces(verts, &removed, vec![top_spec, front_spec, vanishing_strip])
            .expect(
                "replace_faces must prune vanishing face and split opposite edge at mid-vertex",
            );
        let topo = updated.topology_summary();
        assert_eq!(topo.open_edges, 0);
        assert_eq!(topo.nonmanifold_edges, 0);
        assert_eq!(updated.faces().len(), 6);
        let (vol, area) = updated.exact_volume_and_area();
        assert!((vol - 8.0).abs() < 1.0e-8); // H-3: unit test volume tolerance
        assert!((area - 24.0).abs() < 1.0e-8); // H-3: unit test area tolerance
    }
}

#[cfg(test)]
mod curved_area_tests {
    use super::*;
    use std::f64::consts::PI;

    const TIGHT_REL: f64 = 1.0e-10; // H-3: dimensionless quadrature verification tolerance

    fn assert_close_rel(actual: f64, expected: f64, label: &str) {
        let denom = expected.abs().max(MIN_EXTENT);
        let rel = (actual - expected).abs() / denom;
        assert!(
            rel <= TIGHT_REL,
            "{label}: actual={actual:.15} expected={expected:.15} rel={rel:.3e}"
        );
    }

    #[test]
    fn gk15_integrates_polynomials_through_degree_22_and_singular_sqrt() {
        for k in 0_i32..=11 {
            let deg = 2 * k;
            let exact = 2.0 / f64::from(deg + 1);
            let abs_tol = 1.0e-15; // H-3: dimensionless unit-interval polynomial check
            let (got, _) = gk15_adapt_pair(-1.0, 1.0, abs_tol, 0.0, 0, MAX_ADAPT_DEPTH, &mut |x| {
                (x.powi(deg), 0.0)
            });
            assert!(
                (got - exact).abs() <= 1.0e-14, // H-3: dimensionless polynomial error bound
                "deg={deg}: got={got} exact={exact}"
            );
        }
        // Adaptive bisection handles an endpoint sqrt singularity cleanly.
        let sing_tol = 1.0e-14; // H-3: dimensionless unit-interval singularity check
        let (got_sqrt, _) =
            gk15_adapt_pair(0.0, 1.0, sing_tol, 0.0, 0, 16, &mut |x| (x.sqrt(), 0.0));
        assert!(
            (got_sqrt - 2.0 / 3.0).abs() <= 1.0e-12, // H-3: dimensionless adaptive error bound
            "sqrt: got={got_sqrt}"
        );
    }

    #[test]
    fn analytic_chart_sphere_measures_polar_caps_napkin_ring_and_cavities() {
        let r = 3.0_f64;
        let offset = [12.0, -7.5, 4.25];
        let mk_pts =
            |raw: &[[f64; 3]]| -> Vec<[f64; 3]> { raw.iter().map(|&p| add(p, offset)).collect() };
        let carrier_out = FaceCarrier::Sphere {
            center: offset,
            radius: r,
            outward_radial: true,
            net: None,
        };
        let carrier_in = FaceCarrier::Sphere {
            center: offset,
            radius: r,
            outward_radial: false,
            net: None,
        };
        let chart_out = AnalyticChart::of(&carrier_out).expect("sphere chart");
        let chart_in = AnalyticChart::of(&carrier_in).expect("sphere cavity chart");

        // 1. North polar cap above phi = pi/6 (sin(pi/6) = 0.5):
        //    ring has 16 points at phi = pi/6 traversed CCW around +Z.
        let phi0 = PI / 6.0;
        let m = 16usize;
        let ring: Vec<[f64; 3]> = (0..m)
            .map(|k| {
                let th = std::f64::consts::TAU * (k as f64) / (m as f64);
                [
                    r * phi0.cos() * th.cos(),
                    r * phi0.cos() * th.sin(),
                    r * phi0.sin(),
                ]
            })
            .collect();
        let pts = mk_pts(&ring);
        let cap_face = ResultFace {
            id: FaceId(1),
            group_id: FaceId(1),
            carrier: carrier_out.clone(),
            outer: (0..m).collect(),
            holes: Vec::new(),
            provenance: None,
            area: 0.0,
            centroid: offset,
        };
        let loops = chart_out
            .loops_unwrapped(&pts, &cap_face)
            .expect("polar cap loops");
        let empty_strips = vec![(0..m).map(|_| None).collect()];
        let meas = chart_out.measure_with_strips(&pts, &cap_face, &loops, &empty_strips, offset, r);
        let expected_cap_area = 2.0 * PI * r * r * (1.0 - phi0.sin());
        assert_close_rel(meas.area, expected_cap_area, "sphere_north_polar_cap_area");
        // Volume of cap = (pi/3)*h^2*(3r - h) with h = r*(1 - sin(phi0));
        // at ref_pt = offset, sphere center flux is 3*V_cone_plus_cap = R * A_cap!
        assert_close_rel(
            meas.flux,
            r * expected_cap_area,
            "sphere_north_polar_cap_flux",
        );

        // 2. Spherical cavity cap (outward_radial = false, reversed loop).
        let rev_outer: Vec<usize> = (0..m).rev().collect();
        let cav_face = ResultFace {
            id: FaceId(2),
            group_id: FaceId(2),
            carrier: carrier_in.clone(),
            outer: rev_outer,
            holes: Vec::new(),
            provenance: None,
            area: 0.0,
            centroid: offset,
        };
        let cav_loops = chart_in
            .loops_unwrapped(&pts, &cav_face)
            .expect("cavity cap loops");
        let cav_meas =
            chart_in.measure_with_strips(&pts, &cav_face, &cav_loops, &empty_strips, offset, r);
        assert_close_rel(cav_meas.area, expected_cap_area, "sphere_cavity_cap_area");
        assert_close_rel(
            cav_meas.flux,
            -r * expected_cap_area,
            "sphere_cavity_cap_flux",
        );

        // 3. Spherical napkin ring zone between phi = -pi/6 and phi = +pi/6.
        let mut zone_raw = Vec::with_capacity(2 * m);
        for k in 0..m {
            let th = std::f64::consts::TAU * (k as f64) / (m as f64);
            zone_raw.push([
                r * (-phi0).cos() * th.cos(),
                r * (-phi0).cos() * th.sin(),
                r * (-phi0).sin(),
            ]);
        }
        for k in 0..m {
            let th = std::f64::consts::TAU * (k as f64) / (m as f64);
            zone_raw.push([
                r * phi0.cos() * th.cos(),
                r * phi0.cos() * th.sin(),
                r * phi0.sin(),
            ]);
        }
        let zone_pts = mk_pts(&zone_raw);
        let zone_face = ResultFace {
            id: FaceId(3),
            group_id: FaceId(3),
            carrier: carrier_out.clone(),
            outer: (0..m).collect(),
            holes: vec![(m..2 * m).rev().collect()],
            provenance: None,
            area: 0.0,
            centroid: offset,
        };
        let zone_loops = chart_out
            .loops_unwrapped(&zone_pts, &zone_face)
            .expect("napkin ring loops");
        let zone_strips = vec![
            (0..m).map(|_| None).collect(),
            (0..m).map(|_| None).collect(),
        ];
        let zone_meas = chart_out.measure_with_strips(
            &zone_pts,
            &zone_face,
            &zone_loops,
            &zone_strips,
            offset,
            r,
        );
        let expected_zone_area = 4.0 * PI * r * r * phi0.sin();
        assert_close_rel(
            zone_meas.area,
            expected_zone_area,
            "sphere_napkin_ring_area",
        );
        assert_close_rel(
            zone_meas.flux,
            r * expected_zone_area,
            "sphere_napkin_ring_flux",
        );
    }

    #[test]
    fn analytic_chart_torus_measures_axis_encircling_band() {
        let big_r = 5.0_f64;
        let small_r = 1.5_f64;
        let offset = [-4.0, 9.0, 2.5];
        let carrier = FaceCarrier::Torus {
            center: offset,
            axis: [0.0, 0.0, 1.0],
            major_radius: big_r,
            minor_radius: small_r,
            outward_radial: true,
            net: None,
        };
        let chart = AnalyticChart::of(&carrier).expect("torus chart");
        // Torus zone for v in [-pi/4, +pi/4] (outer equator band).
        let v0 = -PI / 4.0;
        let v1 = PI / 4.0;
        let m = 16usize;
        let mut pts = Vec::with_capacity(2 * m);
        for v in [v0, v1] {
            let rho = big_r + small_r * v.cos();
            let z = small_r * v.sin();
            for k in 0..m {
                let u = std::f64::consts::TAU * (k as f64) / (m as f64);
                pts.push(add([rho * u.cos(), rho * u.sin(), z], offset));
            }
        }
        let face = ResultFace {
            id: FaceId(10),
            group_id: FaceId(10),
            carrier,
            outer: (0..m).collect(),
            holes: vec![(m..2 * m).rev().collect()],
            provenance: None,
            area: 0.0,
            centroid: offset,
        };
        let loops = chart
            .loops_unwrapped(&pts, &face)
            .expect("torus band loops");
        let strips = vec![
            (0..m).map(|_| None).collect(),
            (0..m).map(|_| None).collect(),
        ];
        let meas = chart.measure_with_strips(&pts, &face, &loops, &strips, offset, big_r);
        let expected_area =
            2.0 * PI * small_r * (big_r * (v1 - v0) + small_r * (v1.sin() - v0.sin()));
        assert_close_rel(meas.area, expected_area, "torus_equator_band_area");
    }

    #[test]
    fn cone_apex_blow_up_measures_exact_sector_and_rejects_opposite_nappe() {
        // Test across micro, unit, and macro scales plus far translation.
        for (scale_s, shift) in [
            (1.0e-3_f64, [0.0, 0.0, 0.0]), // H-3: dimensionless test scale
            (1.0_f64, [1.2345e4, -2.3456e4, 3.4567e4]),
            (1.0e3_f64, [0.0, 0.0, 0.0]),
        ] {
            let r = 3.0 * scale_s;
            let h = 4.0 * scale_s;
            let slant = r.hypot(h);
            let half_angle = (r / h).atan();
            let apex = add([0.0, 0.0, h], shift);
            let axis = [0.0, 0.0, -1.0];
            let carrier = FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                outward_radial: true,
                net: None,
            };
            let base_chart = AnalyticChart::of(&carrier).expect("cone chart");

            // 270-degree cone sector meeting apex: tests inter-ruling theta_in -> theta_out > pi!
            let m = 24usize;
            let mut pts = vec![apex];
            for k in 0..=m {
                let th = (1.5 * PI) * (k as f64) / (m as f64);
                pts.push(add([r * th.cos(), r * th.sin(), 0.0], shift));
            }
            // Outward orientation on cone pointing down from apex:
            // apex -> last -> ... -> first -> apex (Wait: check sign via cross product).
            let mut outer = vec![0usize];
            for k in (1..=m + 1).rev() {
                outer.push(k);
            }
            let face = ResultFace {
                id: FaceId(20),
                group_id: FaceId(20),
                carrier: carrier.clone(),
                outer,
                holes: Vec::new(),
                provenance: None,
                area: 0.0,
                centroid: shift,
            };
            let chart = base_chart.of_face(&pts, &face).expect("cone of_face");
            let loops = chart
                .loops_unwrapped(&pts, &face)
                .expect("cone 270-deg apex loop");
            let strips = vec![(0..loops[0].coords.len()).map(|_| None).collect()];
            let meas = chart.measure_with_strips(&pts, &face, &loops, &strips, shift, slant);
            let expected_area = 0.75 * PI * r * slant;
            assert_close_rel(meas.area, expected_area, "cone_270_apex_area");

            // Opposite nappe vertex must be rejected (`along < -apex_tol`).
            let opp_pts = vec![
                apex,
                add([r, 0.0, 2.0 * h], shift),
                add([0.0, r, 0.0], shift),
            ];
            let opp_face = ResultFace {
                id: FaceId(21),
                group_id: FaceId(21),
                carrier,
                outer: vec![0, 1, 2],
                holes: Vec::new(),
                provenance: None,
                area: 0.0,
                centroid: shift,
            };
            assert!(chart.loops_unwrapped(&opp_pts, &opp_face).is_none());
        }
    }

    #[test]
    fn cobb_sphere_recognition_rejects_non_spherical_degree_4_4_patch() {
        // Construct an ellipsoid (4,4) patch (not spherical) and ensure Cobb recognition rejects it.
        let knots = vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let mut points = Vec::with_capacity(25);
        let mut verts = Vec::new();
        for j in 0..5 {
            for i in 0..5 {
                let u = i as f64 / 4.0;
                let v = j as f64 / 4.0;
                points.push([u, v, 0.2 * u * (1.0 - u) + 0.5 * v * (1.0 - v)]);
            }
        }
        for &uv in &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            verts.push([uv[0], uv[1], 0.0]);
        }
        let net = RationalNet::from_parts(
            4,
            4,
            knots.clone(),
            knots,
            points,
            vec![1.0; 25],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("net");
        assert!(
            recognize_sphere_from_net(&verts, &[0, 1, 2, 3], &net, Some(net.clone()), 1.0)
                .is_none()
        );
    }

    #[test]
    fn hole_loops_on_net_accepts_pole_and_subtracts_hole_area() {
        // Degree-(2,1) curved surface S(u, v) = (u, u*v, u^2) with a collapsed
        // pole at u = 0 and a CW interior hole in (u, v).
        // ||S_u x S_v|| = u * sqrt(1 + 4*u^2), exact antiderivative (1 + 4*u^2)^(3/2) / 12.
        let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 1.0, 1.0];
        let points = vec![
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.5, 0.5, 0.0],
            [1.0, 1.0, 1.0],
        ];
        let loop_uv = vec![[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
        let net = RationalNet::from_parts_with_pole(
            2,
            1,
            ku,
            kv,
            points,
            vec![1.0; 6],
            loop_uv,
            0,
            [0.0, 0.0],
        )
        .expect("pole net");
        let pt_uv = |u: f64, v: f64| [u, u * v, u * u];
        let verts = vec![
            pt_uv(0.0, 0.0),
            pt_uv(1.0, 0.0),
            pt_uv(1.0, 1.0),
            // Hole [0.5, 0.25] -> [0.5, 0.75] -> [0.8, 0.75] -> [0.8, 0.25] (CW in uv).
            pt_uv(0.5, 0.25),
            pt_uv(0.5, 0.75),
            pt_uv(0.8, 0.75),
            pt_uv(0.8, 0.25),
        ];
        let hole_uvs = hole_loops_on_net(&verts, &[vec![3, 4, 5, 6]], &net)
            .expect("hole_loops_on_net must allow pole nets");
        assert_eq!(hole_uvs.len(), 1);
        let boundary = topology_summary_tests::make_boundary(
            topology_summary_tests::box_verts(0.0, 0.0, 0.0, 1.0),
            topology_summary_tests::box_faces(0),
        );
        let tbl = ResultTable {
            revision: 0,
            vertices: verts
                .into_iter()
                .enumerate()
                .map(|(i, point)| ResultVertex {
                    id: VertexId(i as u64),
                    point,
                })
                .collect(),
            faces: vec![ResultFace {
                id: FaceId(1),
                group_id: FaceId(1),
                carrier: FaceCarrier::Rational { net },
                outer: vec![0, 1, 2],
                holes: vec![vec![3, 4, 5, 6]],
                provenance: None,
                area: 0.0,
                centroid: [0.5, 0.25, 0.3],
            }],
            edges: Vec::new(),
            boundary,
            witnesses: Vec::new(),
        };
        assert!(matches!(
            tbl.faces()[0].carrier,
            FaceCarrier::Rational { .. }
        ));
        let band_area = |u0: f64, u1: f64, dv: f64| {
            dv * ((1.0 + 4.0 * u1 * u1).powf(1.5) - (1.0 + 4.0 * u0 * u0).powf(1.5)) / 12.0
        };
        let expected = band_area(0.0, 1.0, 1.0) - band_area(0.5, 0.8, 0.5);
        let (_, area) = tbl.exact_volume_and_area();
        assert_close_rel(area, expected, "pole_net_with_hole_subtracts_hole_area");
    }

    #[test]
    fn logical_edge_sort_key_is_scale_and_translation_invariant() {
        use topology_summary_tests::{box_faces, box_verts, make_table};
        let make_edges = |scale_s: f64, shift: [f64; 3]| {
            let verts = box_verts(shift[0], shift[1], shift[2], 2.0 * scale_s);
            let faces = box_faces(0);
            let tbl = make_table(verts, faces);
            tbl.logical_edges()
                .map(|e| (e.handle.face_a, e.handle.face_b, e.handle.restriction))
                .collect::<Vec<_>>()
        };
        let ref_edges = make_edges(1.0, [0.0, 0.0, 0.0]);
        assert_eq!(
            make_edges(1.0e-3, [0.0, 0.0, 0.0]), // H-3: dimensionless test scale
            ref_edges
        );
        assert_eq!(make_edges(1.0e3, [1.2e6, -3.4e6, 5.6e6]), ref_edges);
    }
}
