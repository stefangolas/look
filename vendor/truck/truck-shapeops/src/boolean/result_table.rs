#![deny(clippy::unwrap_used)]

//! Persistent Result-Level Identity Table (Step 3 P0c).
//!
//! Captures the exact carriers, logical edges, logical faces, stable content-
//! addressed identities, revision stamp, and atomic replacement transaction on
//! top of an assembled [`LeafBoundary`]. Selection queries (P1) and analytic
//! boundary rewrites (P2–P5) read and publish revisions of this table without
//! establishing a secondary topology or rediscovering authored contacts.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};

use super::contact_witness::ContactWitness;
use super::incidence::{
    centroid_diameter, current_model_extent, with_optional_model_extent, ArithmeticBound, ExactBand,
};
use super::nary::{
    assembled_carriers, CarrierClass, CarrierProjection, FaceProvenance, LeafBoundary,
    LeafFaceInput, LeafSolid, RationalNet,
};
use super::nassemble::homology_passes;

const PLANAR_FIT_RATIO: f64 = 1.0e-7; // H-3: dimensionless face planarity deviation ratio
const MIN_EXTENT: f64 = 1.0e-12; // H-3: minimum non-zero extent floor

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
        /// Point on the plane.
        origin: [f64; 3],
        /// Unit outward normal.
        normal: [f64; 3],
        /// First in-plane orthonormal axis.
        u_axis: [f64; 3],
        /// Second in-plane orthonormal axis.
        v_axis: [f64; 3],
    },
    /// Exact right circular cylinder (`outward_radial = true` for boss, `false` for bore).
    Cylinder {
        /// Point on the cylinder axis.
        origin: [f64; 3],
        /// Unit cylinder axis direction.
        axis: [f64; 3],
        /// Cylinder radius.
        radius: f64,
        /// `true` when surface normal points away from the axis; `false` for a bore.
        outward_radial: bool,
        /// Optional carried rational control net when backed by a trimmed NURBS patch.
        net: Option<RationalNet>,
    },
    /// Exact circular cone.
    Cone {
        /// Cone apex coordinates.
        apex: [f64; 3],
        /// Unit cone axis direction from the apex into the cone.
        axis: [f64; 3],
        /// Half-apex angle in radians.
        half_angle: f64,
        /// `true` for convex cone outward normal; `false` for inward cavity.
        outward_radial: bool,
        /// Optional carried rational control net when backed by a trimmed NURBS patch.
        net: Option<RationalNet>,
    },
    /// Exact sphere.
    Sphere {
        /// Sphere center coordinates.
        center: [f64; 3],
        /// Sphere radius.
        radius: f64,
        /// `true` for convex outer sphere; `false` for spherical cavity.
        outward_radial: bool,
        /// Optional carried rational control net when backed by a trimmed NURBS patch.
        net: Option<RationalNet>,
    },
    /// Exact torus.
    Torus {
        /// Torus center coordinates.
        center: [f64; 3],
        /// Unit torus symmetry axis.
        axis: [f64; 3],
        /// Distance from `center` to the tube centerline circle.
        major_radius: f64,
        /// Tube cross-section radius.
        minor_radius: f64,
        /// `true` for outer torus; `false` for toroidal cavity.
        outward_radial: bool,
        /// Optional carried rational control net when backed by a trimmed NURBS patch.
        net: Option<RationalNet>,
    },
    /// General exact rational tensor-product B-spline patch.
    Rational {
        /// Exact carried rational tensor-product B-spline net.
        net: RationalNet,
    },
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

    /// Whether two carriers describe the exact same smooth analytic surface
    /// (with matching orientation) so an internal seam between them is artificial.
    pub fn same_smooth_surface(&self, other: &Self, scale_ref: f64) -> bool {
        let tol = 1.0e-5 * scale_ref.max(1.0);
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
    Line {
        /// Segment start coordinates.
        a: [f64; 3],
        /// Segment end coordinates.
        b: [f64; 3],
    },
    /// Circular arc or full periodic circle.
    Circle {
        /// Circle center coordinates.
        center: [f64; 3],
        /// Unit circle normal axis.
        axis: [f64; 3],
        /// Circle radius.
        radius: f64,
        /// Arc start point coordinates.
        start: [f64; 3],
        /// Arc end point coordinates.
        end: [f64; 3],
        /// `true` for a full closed periodic circle.
        periodic: bool,
    },
    /// General curve restriction represented by its ordered boundary vertices.
    Polyline {
        /// Ordered 3D polyline sample points along the edge.
        points: Vec<[f64; 3]>,
    },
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
    /// Stable topological vertex identity.
    pub id: VertexId,
    /// Cartesian vertex coordinates.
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
    /// Stable topological edge identity.
    pub id: EdgeId,
    /// Replayable handle identifying this edge across revisions.
    pub handle: EdgeHandle,
    /// Representative topological face traversing the chain forward.
    pub face_left: usize,
    /// Representative topological face traversing the chain backward.
    pub face_right: usize,
    /// Logical face group id on the left side.
    pub face_group_left: FaceId,
    /// Logical face group id on the right side.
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
    /// Logical face group identity.
    pub id: FaceId,
    /// Canonical carrier type label (`plane`, `cylinder`, `cone`, etc.).
    pub geom_type: &'static str,
    /// Area-weighted representative center point on the face group.
    pub center: [f64; 3],
    /// Unit outward normal when the group is planar.
    pub normal: Option<[f64; 3]>,
    /// Unit symmetry axis when the group is cylindrical, conical, or toroidal.
    pub axis: Option<[f64; 3]>,
    /// Primary radius when the group carries a cylindrical, spherical, or toroidal surface.
    pub radius: Option<f64>,
    /// Summed surface area across all patches in this logical group.
    pub area: f64,
    /// Topological patch indices belonging to this logical face group.
    pub patch_indices: Vec<usize>,
    /// Active logical edge identities bounding this face group.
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
    /// Exact surface carrier of this replacement face patch.
    pub carrier: FaceCarrier,
    /// Outer vertex loop (indices into `ResultTable::vertices`).
    pub outer: Vec<usize>,
    /// Interior hole loops (indices into `ResultTable::vertices`).
    pub holes: Vec<Vec<usize>>,
    /// Source leaf/face provenance when preserved from an earlier face.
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
        let scale_ref = raw_verts
            .iter()
            .flat_map(|p| p.iter())
            .fold(1.0_f64, |acc, c| acc.max(c.abs()));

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

        let extent = current_model_extent().unwrap_or_else(|| table_scale_ref(&new_vertices));
        with_optional_model_extent(Some(extent), || {
            self.replace_faces_inner(new_vertices, removed_faces, new_faces)
        })
    }

    fn replace_faces_inner(
        &self,
        new_vertices: Vec<[f64; 3]>,
        removed_faces: &BTreeSet<usize>,
        new_faces: Vec<FacePatchSpec>,
    ) -> Result<Self, Cause> {
        let tau = vanishing_exact_band(&new_vertices);
        let mut surviving_curved_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (fi, face) in self.faces.iter().enumerate() {
            if removed_faces.contains(&fi) {
                continue;
            }
            collect_curved_edges(
                &new_vertices,
                &face.carrier,
                &face.outer,
                &face.holes,
                tau,
                &mut surviving_curved_edges,
            );
        }
        let (new_faces, weld_parent, all_curved_edges) =
            collapse_vanishing_faces(&new_vertices, new_faces, &surviving_curved_edges);

        let scale_ref = new_vertices
            .iter()
            .flat_map(|p| p.iter())
            .fold(1.0_f64, |acc, c| acc.max(c.abs()));

        let mut assembled_specs: Vec<FacePatchSpec> = Vec::with_capacity(
            self.faces.len().saturating_sub(removed_faces.len()) + new_faces.len(),
        );

        // Keep all unaffected faces in original order with their exact FaceIds.
        // If vanishing-face collapse welded any vertices, apply the exact same
        // weld + spike cleanup to surviving faces so shared edge vertex indices
        // stay consistent across the entire boundary.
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
            if weld_parent.is_empty() {
                assembled_specs.push(spec);
            } else if let Some(welded) = apply_vertex_weld(spec, &weld_parent, &all_curved_edges) {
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
                    (&face.outer, &face.holes),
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
    /// exact face carriers (exact planar divergence + degree-5 adaptive surface
    /// quadrature on rational nets + boundary strip closure).
    pub fn exact_volume_and_area(&self) -> (f64, f64) {
        let pts: Vec<[f64; 3]> = self.vertices.iter().map(|v| v.point).collect();
        // Shift flux integration to the solid's vertex centroid so thin slabs
        // far from the world origin do not suffer O(R^3) cancellation. By
        // Gauss's theorem on a closed boundary, div(x - c) = 3 identically.
        let ref_pt = if pts.is_empty() {
            [0.0; 3]
        } else {
            let n = pts.len() as f64;
            let mut sum = [0.0; 3];
            for p in &pts {
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
            }
            [sum[0] / n, sum[1] / n, sum[2] / n]
        };
        let mut total_flux = 0.0;
        let mut total_area = 0.0;
        // Track edge images so a planar face meeting a curved face closes the
        // chord-vs-arc sliver strip with exact divergence flux (same principle
        // as `surface_measure.rs`).
        let mut edge_images: BTreeMap<(usize, usize), Vec<(usize, usize, EdgeStrip<'_>)>> =
            BTreeMap::new();

        for face in &self.faces {
            if let Some(chart) = AnalyticChart::of(&face.carrier) {
                if let Some(measured) = chart.measure(&pts, face, ref_pt) {
                    total_flux += measured.flux;
                    total_area += measured.area;
                    for (a, b, strip) in measured.strips {
                        edge_images
                            .entry((a.min(b), a.max(b)))
                            .or_default()
                            .push((a, b, strip));
                    }
                    continue;
                }
            }
            if let Some(net) = face.carrier.rational_net() {
                let hole_uvs = if net.loop_uv().len() == face.outer.len() {
                    hole_loops_on_net(&pts, &face.holes, net)
                } else {
                    None
                };
                if let Some(hole_uvs) = hole_uvs {
                    let (flux, area) = integrate_rational_net_face(net, ref_pt);
                    total_flux += flux;
                    total_area += area;
                    // A hole runs against the outer loop in the chart too, so
                    // its Green integral is the material it removes, negated.
                    for (hole, uvs) in face.holes.iter().zip(&hole_uvs) {
                        let (flux, area) = integrate_net_boundary(net, uvs, ref_pt);
                        total_flux += flux;
                        total_area += area;
                        let m = hole.len();
                        for k in 0..m {
                            let (a, b) = (hole[k], hole[(k + 1) % m]);
                            edge_images.entry((a.min(b), a.max(b))).or_default().push((
                                a,
                                b,
                                EdgeStrip::NetEdge {
                                    net,
                                    ua: uvs[k],
                                    ub: uvs[(k + 1) % m],
                                },
                            ));
                        }
                    }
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
                        edge_images.entry((a.min(b), a.max(b))).or_default().push((
                            a,
                            b,
                            EdgeStrip::NetEdge { net, ua, ub },
                        ));
                    }
                    continue;
                }
            }
            // Planar or faceted face: exact signed vertex-fan flux + exact polygon area.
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
                        .push((from, to, EdgeStrip::Segment(a, b)));
                    // Cross the two shortest edges of triangle (p0, a, b) to avoid
                    // O(L^2 / w) cancellation on high-aspect thin strips (e.g. 10 x 1e-6).
                    let tri_area2 = {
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
                    };
                    total_flux += dot(sub(p0, ref_pt), tri_area2) / 2.0;
                }
            }
        }

        // Close chord-vs-curve strips between opposing faces sharing an edge.
        for uses in edge_images.values() {
            if uses.len() != 2 {
                continue;
            }
            let (a0, b0, ref img0) = uses[0];
            let (a1, b1, ref img1) = uses[1];
            if a0 != b1 || b0 != a1 {
                continue;
            }
            if matches!(img0, EdgeStrip::Segment(..)) && matches!(img1, EdgeStrip::Segment(..)) {
                continue;
            }
            total_flux += strip_flux(img0, img1, ref_pt);
        }

        (total_flux / 3.0, total_area)
    }
}

enum EdgeStrip<'a> {
    Segment([f64; 3], [f64; 3]),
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
}

impl<'a> EdgeStrip<'a> {
    /// Point and derivative with respect to `t`.
    fn eval_d(&self, t: f64) -> ([f64; 3], [f64; 3]) {
        match self {
            Self::Segment(a, b) => (self.eval(t), sub(*b, *a)),
            Self::NetEdge { net, ua, ub } => {
                let uv = [ua[0] + t * (ub[0] - ua[0]), ua[1] + t * (ub[1] - ua[1])];
                match net.eval_jet_uv(uv) {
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
        }
    }

    fn eval(&self, t: f64) -> [f64; 3] {
        match self {
            Self::Segment(a, b) => [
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
        }
    }
}

/// An analytic surface of revolution with a right-handed frame `(e1, e2,
/// axis)` and chart `(theta, x)`: a cylinder `origin + r rho(theta) + x
/// axis`, or a cone `origin + x (cos b axis + sin b rho(theta))` with its
/// apex at `origin` and `x` the slant distance. The flux of the position
/// field through a face, `integral p . n dA`, reduces in this chart to
/// closed forms (cylinder) or one-dimensional rules (cone) over the trim
/// loops, by Green's theorem.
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
    Cylinder { radius: f64 },
    Cone { half_angle: f64 },
}

struct ChartMeasure<'a> {
    flux: f64,
    area: f64,
    strips: Vec<(usize, usize, EdgeStrip<'a>)>,
}

/// How far, relative to a face's size, its net may sit off the surface its
/// closed-form flux integrates (H-3: rounding of an exact conic net is
/// ~1e-13 of its size; a recognized-but-different surface is 1e-5 off).
const CHART_FIT: f64 = 1.0e-9;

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
            _ => return None,
        };
        let axis = normalize(axis)?;
        // The closed form integrates the recognized surface, which recognition
        // accepts within a loose band (a cone of half-angle 5e-5 passes as a
        // cylinder 3 m from the origin). It stands for the face only where
        // the face's exact net lies on it to rounding; otherwise the net is
        // integrated as it is.
        {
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
                    }
                };
                let band = CHART_FIT * size.max(1.0e-9);
                if samples.iter().any(|p| residual(*p) > band) {
                    super::witness::event("result_table", "chart_fit_rejected"); // @witness(result_table.chart_fit_rejected)
                    return None;
                }
            }
        }
        let seed = if axis[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let e1 = normalize(sub(seed, scale(axis, dot(seed, axis))))?;
        let e2 = cross(axis, e1);
        Some(Self {
            origin,
            axis,
            e1,
            e2,
            kind,
        })
    }

    fn rho(&self, theta: f64) -> [f64; 3] {
        add(scale(self.e1, theta.cos()), scale(self.e2, theta.sin()))
    }

    /// The point at `(theta, x)` and its two partial derivatives.
    fn jet(&self, q: [f64; 2]) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let (theta, x) = (q[0], q[1]);
        let rho = self.rho(theta);
        let rho_d = add(scale(self.e1, -theta.sin()), scale(self.e2, theta.cos()));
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
        }
    }

    /// The chart coordinates of the face's loops, unwrapped so each loop is
    /// continuous and all loops share one branch; `None` when a loop winds
    /// around the axis, a cone vertex is at the apex or on the far nappe.
    fn loops(&self, pts: &[[f64; 3]], face: &ResultFace) -> Option<Vec<Vec<[f64; 2]>>> {
        let tau = std::f64::consts::TAU;
        let wrap = |d: f64| {
            let d = d.rem_euclid(tau);
            if d > std::f64::consts::PI {
                d - tau
            } else {
                d
            }
        };
        let mut reference: Option<f64> = None;
        let mut out = Vec::with_capacity(1 + face.holes.len());
        for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
            if lp.len() < 3 {
                return None;
            }
            let mut coords: Vec<[f64; 2]> = Vec::with_capacity(lp.len());
            let mut previous: Option<f64> = None;
            for &vi in lp {
                let d = sub(*pts.get(vi)?, self.origin);
                let along = dot(d, self.axis);
                let raw = dot(d, self.e2).atan2(dot(d, self.e1));
                let x = match self.kind {
                    ChartKind::Cylinder { .. } => along,
                    ChartKind::Cone { .. } => {
                        let slant = norm(d);
                        if !(slant > 1.0e-9 * (1.0 + norm(self.origin))) || along <= 0.0 {
                            return None;
                        }
                        slant
                    }
                };
                let theta = match previous {
                    Some(p) => p + wrap(raw - p),
                    None => match reference {
                        Some(r) => r + wrap(raw - r),
                        None => raw,
                    },
                };
                reference.get_or_insert(theta);
                previous = Some(theta);
                coords.push([theta, x]);
            }
            let closing = coords[0][0] - coords[coords.len() - 1][0];
            if (closing - wrap(closing)).abs() > 1.0e-9 {
                return None;
            }
            out.push(coords);
        }
        Some(out)
    }

    /// The face's flux and area, with its edges as chart-straight images;
    /// `None` when the chart cannot hold the face (see [`Self::loops`]).
    fn measure<'a>(
        &self,
        pts: &[[f64; 3]],
        face: &ResultFace,
        ref_pt: [f64; 3],
    ) -> Option<ChartMeasure<'a>> {
        // A cone's recognised axis may point at the other nappe: turn the
        // frame to the side the face is on.
        let mut chart = *self;
        match self.kind {
            ChartKind::Cone { .. } => {
                let first = *pts.get(*face.outer.first()?)?;
                if dot(sub(first, self.origin), self.axis) < 0.0 {
                    chart.axis = scale(self.axis, -1.0);
                    chart.e2 = cross(chart.axis, chart.e1);
                }
            }
            ChartKind::Cylinder { .. } => {
                // Align e1 with the mean radial direction of the outer loop so theta is
                // centered near 0 and SO(3)-equivariant under rigid transforms.
                let mut sum_rad = [0.0_f64; 3];
                let mut rad_count = 0usize;
                for &vi in &face.outer {
                    if let Some(&p) = pts.get(vi) {
                        let d = sub(p, chart.origin);
                        let rad = sub(d, scale(chart.axis, dot(d, chart.axis)));
                        if let Some(u) = normalize(rad) {
                            sum_rad = add(sum_rad, u);
                            rad_count += 1;
                        }
                    }
                }
                const CYL_RAD_ALIGN_MIN_RATIO: f64 = 1.0e-6; // H-3: dimensionless radial-alignment symmetry guard
                let rad_len = norm(sum_rad);
                if rad_count > 0 && rad_len > CYL_RAD_ALIGN_MIN_RATIO * (rad_count as f64) {
                    let raw = scale(sum_rad, 1.0 / rad_len);
                    let ortho = sub(raw, scale(chart.axis, dot(raw, chart.axis)));
                    if let Some(e1) = normalize(ortho) {
                        if let Some(e2) = normalize(cross(chart.axis, e1)) {
                            chart.e1 = e1;
                            chart.e2 = e2;
                        }
                    }
                }
            }
        }
        chart.measure_oriented(pts, face, ref_pt)
    }

    fn measure_oriented<'a>(
        &self,
        pts: &[[f64; 3]],
        face: &ResultFace,
        ref_pt: [f64; 3],
    ) -> Option<ChartMeasure<'a>> {
        let loops = self.loops(pts, face)?;
        let (mut flux, mut signed_area) = (0.0, 0.0);
        let mut strips = Vec::new();
        let o = sub(self.origin, ref_pt);
        let (c1, c2, ca) = (dot(o, self.e1), dot(o, self.e2), dot(o, self.axis));
        let cyl_r_plus_c1 = if let ChartKind::Cylinder { radius } = self.kind {
            dot(
                sub(add(self.origin, scale(self.e1, radius)), ref_pt),
                self.e1,
            )
        } else {
            0.0
        };
        for (lp, coords) in std::iter::once(&face.outer)
            .chain(face.holes.iter())
            .zip(&loops)
        {
            let n = coords.len();
            for k in 0..n {
                let (a, b) = (coords[k], coords[(k + 1) % n]);
                let (dt, dx) = (b[0] - a[0], b[1] - a[1]);
                match self.kind {
                    ChartKind::Cylinder { radius } => {
                        signed_area += -0.5 * dt * (a[1] + b[1]);
                        flux += cyl_straight_seg_flux(a, b, radius, cyl_r_plus_c1, [c1, c2]);
                    }
                    ChartKind::Cone { half_angle } => {
                        let (sin_b, cos_b) = half_angle.sin_cos();
                        // The flux density is x sin b [cos b (o . rho) -
                        // sin b (o . axis)], whose theta-primitive F gives
                        // the loop integral of F dx; the area density
                        // x sin b gives theta x sin b.
                        let mut line = 0.0;
                        let mut area_line = 0.0;
                        for (node, weight) in GL8 {
                            let t = 0.5 * (node + 1.0);
                            let theta = a[0] + t * dt;
                            let x = a[1] + t * dx;
                            let primitive = sin_b
                                * (cos_b * (c1 * theta.sin() - c2 * theta.cos())
                                    - sin_b * ca * theta);
                            line += 0.5 * weight * x * primitive * dx;
                            area_line += 0.5 * weight * theta * x * sin_b * dx;
                        }
                        flux += line;
                        signed_area += area_line;
                    }
                }
                let (i, j) = (lp[k], lp[(k + 1) % n]);
                strips.push((i, j, EdgeStrip::Chart { chart: *self, a, b }));
            }
        }
        let (flux, area) = match self.kind {
            ChartKind::Cylinder { radius } => (flux, radius * signed_area.abs()),
            ChartKind::Cone { .. } => (flux, signed_area.abs()),
        };
        Some(ChartMeasure { flux, area, strips })
    }
}

/// Stabilized segment Stokes flux integral on a straight chart segment `[a, b]`
/// of a cylinder (`(theta, x)`), factoring out `r_plus_c1 = (origin + R*e1 - ref_pt) . e1`
/// and using Taylor expansions for small `half = 0.5 * (b[0] - a[0])`.
fn cyl_straight_seg_flux(
    a: [f64; 2],
    b: [f64; 2],
    radius: f64,
    r_plus_c1: f64,
    c_radial: [f64; 2],
) -> f64 {
    let dt = b[0] - a[0];
    if dt == 0.0 {
        return 0.0;
    }
    let dx = b[1] - a[1];
    let mid = 0.5 * (a[0] + b[0]);
    let half = 0.5 * dt;
    let x_mid = 0.5 * (a[1] + b[1]);
    let h2 = half * half;
    const SINC_TAYLOR_LIM: f64 = 1.0e-2; // H-3: dimensionless sinc Taylor cutoff
    let (sinc, one_m_sinc, sinc_m_cos) = if half.abs() < SINC_TAYLOR_LIM {
        (
            1.0 - h2 * (1.0 / 6.0 - h2 * (1.0 / 120.0 - h2 / 5040.0)),
            h2 * (1.0 / 6.0 - h2 * (1.0 / 120.0 - h2 * (1.0 / 5040.0 - h2 / 362_880.0))),
            h2 * (1.0 / 3.0 - h2 * (1.0 / 30.0 - h2 * (1.0 / 840.0 - h2 / 45_360.0))),
        )
    } else {
        let s = half.sin() / half;
        (s, 1.0 - s, s - half.cos())
    };
    let (sin_m, cos_m) = mid.sin_cos();
    let sin_half_m = (0.5 * mid).sin();
    let one_m_cos_m = 2.0 * sin_half_m * sin_half_m;
    let int_1_m_cos = one_m_cos_m + cos_m * one_m_sinc;
    let [c1, c2] = c_radial;
    let term_rpc1 = -radius * dt * x_mid * r_plus_c1;
    let term_c1 = radius * c1 * (dt * x_mid * int_1_m_cos + dx * sin_m * sinc_m_cos);
    let term_c2 = -radius * c2 * (dt * x_mid * sin_m * sinc + dx * cos_m * sinc_m_cos);
    term_rpc1 + term_c1 + term_c2
}

/// Flux of the ruled strip between `img0(t)` (forward) and `img1(1 - t)` (reversed),
/// scaled by 3 (matches `total_flux` before `/ 3.0`).
///
/// The strip `S(t, s) = p + s d`, `d = q - p`, `q(t) = img1(1 - t)`, oriented
/// `p -> q` then along `t`. Its flux `S . (S_s x S_t)` is linear in `s`, so the
/// ruling direction integrates exactly:
/// `-(p . (p' x d) + p . (d' x d) / 2)`; the edge direction is integrated by
/// composite Gauss-Legendre.
fn strip_flux(img0: &EdgeStrip<'_>, img1: &EdgeStrip<'_>, ref_pt: [f64; 3]) -> f64 {
    const PIECES: usize = 8;
    // 8-point Gauss-Legendre on [-1, 1].
    const GL: [(f64, f64); 8] = [
        (-0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
        (-0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
        (-0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
        (-0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
        (0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
        (0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
        (0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
        (0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
    ];
    let mut flux = 0.0;
    for piece in 0..PIECES {
        let a = piece as f64 / PIECES as f64;
        let h = 1.0 / PIECES as f64;
        for (x, w) in GL {
            let t = a + 0.5 * h * (x + 1.0);
            let (p, dp) = img0.eval_d(t);
            let (q, dq_rev) = img1.eval_d(1.0 - t);
            let dq = scale(dq_rev, -1.0);
            let d = sub(q, p);
            let dd = sub(dq, dp);
            let ps = sub(p, ref_pt);
            let integrand = -(det3(ps, dp, d) + 0.5 * det3(ps, dd, d));
            flux += 0.5 * h * w * integrand;
        }
    }
    flux
}

/// Adaptive degree-5 Dunavant quadrature of `(flux_x3, area)` over a [`RationalNet`]'s
/// `loop_uv` polygon.
/// The chart loops of `holes` on `net`, whose loop is the face's outer
/// loop: `Some(vec![])` for a face without holes, `None` when a hole vertex
/// is off the net or a hole does not run against the outer loop in the
/// chart (its integral would then add material instead of removing it).
fn hole_loops_on_net(
    vertices: &[[f64; 3]],
    holes: &[Vec<usize>],
    net: &RationalNet,
) -> Option<Vec<Vec<[f64; 2]>>> {
    if net.pole().is_some() && !holes.is_empty() {
        return None;
    }
    let outer_sense = shoelace(net.loop_uv()).signum();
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
        return integrate_net_boundary(net, &poly, ref_pt);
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

/// 8-point Gauss-Legendre on [-1, 1].
const GL8: [(f64, f64); 8] = [
    (-0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
    (-0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
    (-0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
    (-0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
    (0.183_434_642_495_649_8, 0.362_683_783_378_362_0),
    (0.525_532_409_916_329_0, 0.313_706_645_877_887_3),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_5),
    (0.960_289_856_497_536_2, 0.101_228_536_290_376_3),
];

/// Pieces each knot span of a rational net is split into by the boundary
/// integral's Gauss rules.
const RATIONAL_PIECES: usize = 4;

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

/// `(flux_x3, area)` of a net over its chart polygon `poly` by Green's
/// theorem: with `F(u, v) = integral_0^u f(s, v) ds`, the double integral of
/// `f` over the polygon is the boundary integral of `F dv`. The inner
/// integral is split at the knots it crosses and each boundary side at the
/// knot lines it crosses, so every Gauss rule sees one polynomial (or
/// rational) piece and the result does not depend on how dense or thin the
/// trim is. The inner direction is the one with fewer knot spans. The area
/// takes the polygon's orientation out (it is unsigned).
fn integrate_net_boundary(net: &RationalNet, poly: &[[f64; 2]], ref_pt: [f64; 3]) -> (f64, f64) {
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
    // A polynomial piece is integrated exactly by the 8-point rule; a
    // rational one (unequal weights) is not, and each piece is split further.
    let rational = net.weights().windows(2).any(|w| w[0] != w[1]);
    let pieces = if rational { RATIONAL_PIECES } else { 1 };
    let refine = |cuts: &[f64]| -> Vec<f64> {
        let mut out = Vec::with_capacity(cuts.len() * pieces);
        for w in cuts.windows(2) {
            for j in 0..pieces {
                out.push(w[0] + (w[1] - w[0]) * j as f64 / pieces as f64);
            }
        }
        out.extend(cuts.last().copied());
        out
    };
    let primitive = |x: f64, y: f64| -> (f64, f64) {
        let mut cuts = vec![inner_start];
        cuts.extend(inner_knots.iter().copied().filter(|&k| k < x));
        cuts.push(x);
        let cuts = refine(&cuts);
        let (mut f, mut a) = (0.0, 0.0);
        for w in cuts.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            let h = hi - lo;
            if h == 0.0 {
                continue;
            }
            for (g, wt) in GL8 {
                let s = lo + 0.5 * h * (g + 1.0);
                let uv = at(s, y);
                let (ff, aa) = eval_net_flux_area(net, uv[0], uv[1], ref_pt);
                f += 0.5 * h * wt * ff;
                a += 0.5 * h * wt * aa;
            }
        }
        (f, a)
    };
    let mut all_knots: Vec<(usize, f64)> = ku.iter().map(|&k| (0, k)).collect();
    all_knots.extend(kv.iter().map(|&k| (1, k)));
    let (mut flux, mut area) = (0.0, 0.0);
    let n = poly.len();
    for i in 0..n {
        let (p0, p1) = (poly[i], poly[(i + 1) % n]);
        let d_outer = p1[outer] - p0[outer];
        if d_outer == 0.0 {
            continue;
        }
        // Pieces of the side between the knot lines it crosses.
        let mut ts = vec![0.0, 1.0];
        for &(axis, k) in &all_knots {
            let (a, b) = (p0[axis], p1[axis]);
            if (a - k) * (b - k) < 0.0 {
                ts.push((k - a) / (b - a));
            }
        }
        ts.sort_by(f64::total_cmp);
        let ts = refine(&ts);
        for w in ts.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            let h = hi - lo;
            if h <= 0.0 {
                continue;
            }
            for (g, wt) in GL8 {
                let t = lo + 0.5 * h * (g + 1.0);
                let q = [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1])];
                let (f, a) = primitive(q[inner], q[outer]);
                flux += 0.5 * h * wt * f * d_outer;
                area += 0.5 * h * wt * a * d_outer;
            }
        }
    }
    (sense * flux, (sense * area).abs())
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

fn eval_net_flux_area(net: &RationalNet, u: f64, v: f64, ref_pt: [f64; 3]) -> (f64, f64) {
    let Some((p, du, dv)) = net.eval_jet_uv([u, v]) else {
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
    let tol_f = 1.0e-11 * (1.0 + fine.0.abs());
    let tol_a = 1.0e-11 * (1.0 + fine.1.abs());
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
    if !(radius > 1.0e-6) {
        return false;
    }
    for k in 0..n {
        if seg_circle_edge.get(&(outer[k], outer[(k + 1) % n])) != Some(&ei) {
            return false;
        }
    }
    let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
    let r_tol = 1.0e-4 * radius.max(1.0);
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
                if radius > 1.0e-6 {
                    let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
                    let r_tol = 1.0e-4 * radius.max(1.0);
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
fn emit_holed_planar_circular_collars(
    pts: &mut Vec<[f64; 3]>,
    loops: (&[usize], &[Vec<usize>]),
    carrier: &FaceCarrier,
    edges: &[ResultEdge],
    seg_circle_edge: &HashMap<(usize, usize), usize>,
    twin_face: &HashMap<(usize, usize), usize>,
    face_inputs: &mut Vec<LeafFaceInput>,
) -> bool {
    let (outer, holes) = loops;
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
            if !(radius > 1.0e-6) {
                return None;
            }
            for k in 0..n {
                if seg_circle_edge.get(&(ring_in[k], ring_in[(k + 1) % n])) != Some(&ei) {
                    return None;
                }
            }
            let c_plane = sub(center, scale(normal, dot(sub(center, origin), normal)));
            let r_tol = 1.0e-4 * radius.max(1.0);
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
                if r_in <= 1.0e-5 {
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
    scale_ref: f64,
) -> FaceCarrier {
    let outer = face.outer_loop();
    let newell = loop_newell(vertices, outer);
    let loop_normal = normalize(newell);

    // Check if the face carries a rational net directly or via its source face.
    let net_opt = face.net().or(src_net);

    // 1. Check planarity: authored PlanarFrame OR all vertices + net control points coplanar.
    let authored_planar = face.span_uv_domain().or(src_proj);
    if let Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) = authored_planar {
        let mut n =
            normalize(cross(e1, e2)).unwrap_or_else(|| loop_normal.unwrap_or([0.0, 0.0, 1.0]));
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

    if let Some(n) = loop_normal {
        let p0 = vertices[outer[0]];
        let tol = 1.0e-7 * scale_ref.max(1.0);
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
        // A trimmed face keeps its source net only with a chart loop that
        // matches its own boundary; the net's volume and re-entry use it.
        let clipped_net = recover_face_net(vertices, face, net);
        if is_quadric_candidate {
            if let Some(cyl) =
                recognize_cylinder_from_net(vertices, outer, net, clipped_net.clone(), scale_ref)
            {
                return cyl;
            }
            if let Some(sph) =
                recognize_sphere_from_net(vertices, outer, net, clipped_net.clone(), scale_ref)
            {
                return sph;
            }
            if let Some(tor) =
                recognize_torus_from_net(vertices, outer, net, clipped_net.clone(), scale_ref)
            {
                return tor;
            }
            if let Some(cone) =
                recognize_cone_from_net(vertices, outer, net, clipped_net.clone(), scale_ref)
            {
                return cone;
            }
        }
        if let Some(cn) = clipped_net {
            return FaceCarrier::Rational { net: cn };
        }
        // Only fall back to the unclipped source net if its loop actually
        // matches this face's vertices (otherwise exact_volume_and_area would
        // integrate the entire untrimmed source patch).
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
                d <= 1.0e-5 * scale_ref.max(1.0)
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
    if src_net.loop_uv().len() == outer.len() {
        let mut exact = true;
        for (&vi, &uv) in outer.iter().zip(src_net.loop_uv().iter()) {
            let Some(ep) = src_net.eval_uv(uv) else {
                exact = false;
                break;
            };
            let p = vertices[vi];
            let tol = 1.0e-5 * (1.0 + norm(p));
            if norm(sub(ep, p)) > tol {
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
    for &vi in loop_ {
        let p = vertices[vi];
        let tol = 1.0e-4 * (1.0 + norm(p));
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
    let eps = 1.0e-12 * (1.0 + norm(target));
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
        if det.abs() < 1.0e-24 {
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
    let tol = 1.0e-4 * (1.0 + norm(target));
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
    scale_ref: f64,
) -> Option<FaceCarrier> {
    let tol = 1.0e-5 * scale_ref.max(1.0);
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
        if !(radius > 1.0e-9 && radius.is_finite()) {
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
    scale_ref: f64,
) -> Option<FaceCarrier> {
    let tol = 1.0e-5 * scale_ref.max(1.0);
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
    let center = scale(add(c0, c1), 0.5);
    let radius = norm(sub(p0, center));
    if !(radius > 1.0e-9 && radius.is_finite()) {
        return None;
    }
    for iu in 0..=4 {
        let u = iu as f64 / 4.0;
        for iv in 0..=4 {
            let v = iv as f64 / 4.0;
            let p = net.eval_uv([u, v])?;
            if (norm(sub(p, center)) - radius).abs() > tol {
                return None;
            }
        }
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
    scale_ref: f64,
) -> Option<FaceCarrier> {
    let (du, dv) = net.degrees();
    if du < 2 || dv < 2 {
        return None;
    }
    let tol = 1.0e-5 * scale_ref.max(1.0);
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
        if (minor0 - minor1).abs() > tol || (minor0 - minor2).abs() > tol || minor0 < 1.0e-9 {
            continue;
        }
        let (center, axis, major) = circumcircle_3d(c0, c1, c2)?;
        if major < 1.0e-9 {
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
    scale_ref: f64,
) -> Option<FaceCarrier> {
    let tol = 1.0e-5 * scale_ref.max(1.0);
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
        if let (
            FaceCarrier::Plane {
                origin: o1,
                normal: n1,
                ..
            },
            FaceCarrier::Plane {
                origin: o2,
                normal: n2,
                ..
            },
        ) = (&faces[fi].carrier, &faces[fj].carrier)
        {
            let pair_arith = ArithmeticBound::of_coords(&[*o1, *o2]).as_f64();
            let coplanar_tol = (PLANAR_FIT_RATIO * scale_ref.max(MIN_EXTENT)).max(pair_arith);
            if dot(*n1, *n2) > 1.0 - 1.0e-11 // H-3: exact coplanar normal dot bound
                && dot(sub(*o2, *o1), *n1).abs() <= coplanar_tol
            {
                adj.entry(fi).or_default().push(fj);
                adj.entry(fj).or_default().push(fi);
            }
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
    let comp_pts: Vec<[f64; 3]> = comp
        .iter()
        .flat_map(|&fi| {
            faces[fi]
                .outer
                .iter()
                .chain(faces[fi].holes.iter().flatten())
        })
        .filter_map(|&vi| pts.get(vi).copied())
        .collect();
    let comp_span = centroid_diameter(comp_pts.iter())
        .filter(|s| *s > 0.0)
        .unwrap_or(scale_ref)
        .max(MIN_EXTENT);
    let comp_tol =
        (PLANAR_FIT_RATIO * comp_span).max(ArithmeticBound::of_coords(&comp_pts).as_f64());
    if comp_pts
        .iter()
        .any(|&p| dot(sub(p, origin), normal).abs() > comp_tol)
    {
        return None;
    }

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

    let mut outers: Vec<(Vec<usize>, Vec<[f64; 2]>, f64)> = Vec::new();
    let mut holes: Vec<(Vec<usize>, Vec<[f64; 2]>, f64)> = Vec::new();
    for cyc in cycles {
        let p2 = proj2(&cyc);
        let a = area2(&p2);
        if a > 1.0e-10 {
            outers.push((cyc, p2, a));
        } else if a < -1.0e-10 {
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

    if (total_out_area - input_area).abs() > 1.0e-4 * input_area.max(1.0) {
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
/// several spans or halves). Likewise, two coplanar planar patches of the same
/// source leaf that `merge_coplanar_planar_faces` kept separate (e.g. O-grid
/// cap wings preserving curved-boundary nets) share one logical `group_id`.
/// Faces of different leaves, or without a source leaf (authored blends), stay
/// apart.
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
        let same_plane = same_leaf
            && matches!(
                (&carriers[fi], &carriers[fj]),
                (FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. })
            )
            && carriers[fi].same_smooth_surface(&carriers[fj], scale_ref);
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
        if rational_g1
            || same_plane
            || (is_curved && carriers[fi].same_smooth_surface(&carriers[fj], scale_ref))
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
                (c[0] * 1.0e6).round() as i64,
                (c[1] * 1.0e6).round() as i64,
                (c[2] * 1.0e6).round() as i64,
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
    scale_ref: f64,
) -> EdgeCarrier {
    let pts: Vec<[f64; 3]> = chain.iter().map(|&v| vertices[v].point).collect();
    let tol = 1.0e-5 * scale_ref.max(1.0);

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
    let n_hat = normalize(outer_n).unwrap_or([0.0, 0.0, 1.0]);
    let mut area = 0.5 * dot(outer_n, n_hat);
    for h in holes {
        area += 0.5 * dot(loop_newell(vertices, h), n_hat);
    }
    let centroid = carrier
        .rational_net()
        .and_then(|net| net.eval_uv([0.5, 0.5]))
        .unwrap_or_else(|| loop_centroid(vertices, outer));
    (area.abs(), centroid)
}

fn loop_centroid(vertices: &[[f64; 3]], lp: &[usize]) -> [f64; 3] {
    if lp.is_empty() {
        return [0.0; 3];
    }
    let s = lp.iter().fold([0.0; 3], |acc, &vi| add(acc, vertices[vi]));
    scale(s, 1.0 / lp.len() as f64)
}

fn loop_newell(vertices: &[[f64; 3]], lp: &[usize]) -> [f64; 3] {
    let mut n = [0.0; 3];
    let m = lp.len();
    for i in 0..m {
        let a = vertices[lp[i]];
        let b = vertices[lp[(i + 1) % m]];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Whether a planar face without holes has zero width to rounding: twice its
/// area over its perimeter is within the exact band of the model's
/// coordinates. The input tolerance (0.1 mm) would drop real sliver faces and
/// change the volume, so only the exact band decides.
pub(crate) fn is_vanishing_face(pool: &[[f64; 3]], face: &FacePatchSpec) -> bool {
    vanishing_width(pool, face).is_some()
}

fn table_scale_ref(verts: &[[f64; 3]]) -> f64 {
    let extent = centroid_diameter(verts.iter())
        .filter(|e| *e > 0.0)
        .unwrap_or(1.0);
    let arith = ArithmeticBound::of_coords(verts).as_f64();
    extent.max(arith)
}

fn vanishing_exact_band(pool: &[[f64; 3]]) -> f64 {
    let span = current_model_extent().unwrap_or_else(|| table_scale_ref(pool));
    ExactBand::from_span(span).with_arithmetic(ArithmeticBound::of_coords(pool))
}

fn edge_may_curve_on_carrier(
    pool: &[[f64; 3]],
    carrier: &FaceCarrier,
    a: usize,
    b: usize,
    tau: f64,
) -> bool {
    let (Some(pa), Some(pb)) = (pool.get(a).copied(), pool.get(b).copied()) else {
        return false;
    };
    let ab = sub(pb, pa);
    let len = norm(ab);
    if len <= 0.0 {
        return false;
    }
    match carrier {
        FaceCarrier::Plane { .. } | FaceCarrier::Faceted => false,
        FaceCarrier::Cylinder { axis, .. } => {
            let axis_len = norm(*axis);
            if axis_len <= 0.0 {
                return true;
            }
            let dir = scale(ab, 1.0 / len);
            let unit_axis = scale(*axis, 1.0 / axis_len);
            // A cylinder edge is straight iff it is a generator ruling parallel to `axis`.
            norm(cross(dir, unit_axis)) * len > 2.0 * tau
        }
        FaceCarrier::Cone { apex, axis, .. } => {
            if norm(*axis) <= 0.0 {
                return true;
            }
            // A cone edge is straight iff it lies on a generator ray through `apex`.
            let ra = sub(pa, *apex);
            let rlen = norm(ra);
            if rlen <= 2.0 * tau {
                return false;
            }
            let dir = scale(ab, 1.0 / len);
            norm(cross(dir, scale(ra, 1.0 / rlen))) * len > 2.0 * tau
        }
        FaceCarrier::Sphere { .. } | FaceCarrier::Torus { .. } | FaceCarrier::Rational { .. } => {
            true
        }
    }
}

fn collect_curved_edges(
    pool: &[[f64; 3]],
    carrier: &FaceCarrier,
    outer: &[usize],
    holes: &[Vec<usize>],
    tau: f64,
    out: &mut BTreeSet<(usize, usize)>,
) {
    if matches!(carrier, FaceCarrier::Plane { .. } | FaceCarrier::Faceted) {
        return;
    }
    for lp in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        let count = lp.len();
        if count < 2 {
            continue;
        }
        for k in 0..count {
            let a = lp[k];
            let b = lp[(k + 1) % count];
            if a != b && edge_may_curve_on_carrier(pool, carrier, a, b, tau) {
                out.insert((a.min(b), a.max(b)));
            }
        }
    }
}

fn loop_has_curved_edge(outer: &[usize], curved_edges: &BTreeSet<(usize, usize)>) -> bool {
    let count = outer.len();
    if curved_edges.is_empty() || count < 2 {
        return false;
    }
    for k in 0..count {
        let a = outer[k];
        let b = outer[(k + 1) % count];
        if a != b && curved_edges.contains(&(a.min(b), a.max(b))) {
            return true;
        }
    }
    false
}

/// The width of a vanishing face (see [`is_vanishing_face`]), `None` when the
/// face is not planar, has holes, or is wider than the exact band.
fn vanishing_width(pool: &[[f64; 3]], face: &FacePatchSpec) -> Option<f64> {
    let empty = BTreeSet::new();
    vanishing_width_in_context(pool, face, &empty)
}

fn vanishing_width_in_context(
    pool: &[[f64; 3]],
    face: &FacePatchSpec,
    curved_edges: &BTreeSet<(usize, usize)>,
) -> Option<f64> {
    let FaceCarrier::Plane {
        origin,
        u_axis,
        v_axis,
        ..
    } = face.carrier
    else {
        return None;
    };
    if !face.holes.is_empty() {
        return None;
    }
    if loop_has_curved_edge(&face.outer, curved_edges) {
        return None;
    }
    let count = face.outer.len();
    if count < 3 {
        return Some(0.0);
    }
    let point = |v: usize| pool.get(v).copied();
    let mut doubled_area = 0.0f64;
    let mut perimeter = 0.0f64;
    for k in 0..count {
        let (a, b) = (point(face.outer[k])?, point(face.outer[(k + 1) % count])?);
        let project = |p: [f64; 3]| {
            let rel = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
            [
                rel[0] * u_axis[0] + rel[1] * u_axis[1] + rel[2] * u_axis[2],
                rel[0] * v_axis[0] + rel[1] * v_axis[1] + rel[2] * v_axis[2],
            ]
        };
        let (pa, pb) = (project(a), project(b));
        doubled_area += pa[0] * pb[1] - pb[0] * pa[1];
        perimeter += ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
    }
    let width = if perimeter > 0.0 {
        doubled_area.abs() / perimeter
    } else {
        0.0
    };
    (width <= vanishing_exact_band(pool)).then_some(width)
}

fn weld_root(parent: &HashMap<usize, usize>, v: usize) -> usize {
    let mut r = v;
    while let Some(&p) = parent.get(&r) {
        if p == r {
            break;
        }
        r = p;
    }
    r
}

fn weld_loop(lp: &[usize], parent: &HashMap<usize, usize>) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(lp.len());
    for &v in lp {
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
    parent: &HashMap<usize, usize>,
    curved_edges: &BTreeSet<(usize, usize)>,
) -> Option<FacePatchSpec> {
    let orig_holes = face.holes.len();
    face.outer = weld_loop(&face.outer, parent);
    face.holes = face
        .holes
        .iter()
        .map(|h| weld_loop(h, parent))
        .filter(|h| h.len() >= 3)
        .collect();
    if face.holes.len() < orig_holes {
        super::witness::event("blend", "vanishing_hole_collapsed"); // @witness(blend.vanishing_hole_collapsed)
    }
    if face.outer.len() < 3
        && !(face.outer.len() == 2 && loop_has_curved_edge(&face.outer, curved_edges))
    {
        super::witness::event("blend", "vanishing_secondary_face"); // @witness(blend.vanishing_secondary_face)
        return None;
    }
    Some(face)
}

/// Every face a rewrite publishes with zero width (a fillet as wide as its
/// face) vanishes: its two long sides are one line, and the faces on either
/// side meet there. It is dropped and its coincident vertices are welded
/// across all published faces (both new and surviving), graded snapped within
/// the exact band.
fn collapse_vanishing_faces(
    pool: &[[f64; 3]],
    faces: Vec<FacePatchSpec>,
    surviving_curved_edges: &BTreeSet<(usize, usize)>,
) -> (
    Vec<FacePatchSpec>,
    HashMap<usize, usize>,
    BTreeSet<(usize, usize)>,
) {
    let tau = vanishing_exact_band(pool);
    let mut curved_edges = surviving_curved_edges.clone();
    for face in &faces {
        collect_curved_edges(
            pool,
            &face.carrier,
            &face.outer,
            &face.holes,
            tau,
            &mut curved_edges,
        );
    }
    let mut collapsed: Vec<Vec<usize>> = Vec::new();
    let mut kept: Vec<FacePatchSpec> = Vec::with_capacity(faces.len());
    for face in faces {
        match vanishing_width_in_context(pool, &face, &curved_edges) {
            Some(width) => {
                super::dlog::record("blend", "vanishing_face")
                    .outcome("snapped")
                    .gap(width, "exact", tau)
                    .text(|| format!("planar face {:?} trimmed to width {width:.3e}", face.id))
                    .emit();
                super::witness::event("blend", "vanishing_face"); // @witness(blend.vanishing_face)
                collapsed.push(face.outer);
            }
            None => kept.push(face),
        }
    }
    if collapsed.is_empty() {
        return (kept, HashMap::new(), curved_edges);
    }
    let mut parent: HashMap<usize, usize> = HashMap::new();
    let gap = |a: usize, b: usize| match (pool.get(a), pool.get(b)) {
        (Some(p), Some(q)) => {
            ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
        }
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
    let welded_curved: BTreeSet<(usize, usize)> = if parent.is_empty() {
        curved_edges
    } else {
        curved_edges
            .into_iter()
            .filter_map(|(a, b)| {
                let wa = weld_root(&parent, a);
                let wb = weld_root(&parent, b);
                (wa != wb).then_some((wa.min(wb), wa.max(wb)))
            })
            .collect()
    };
    let welded = kept
        .into_iter()
        .filter_map(|face| apply_vertex_weld(face, &parent, &welded_curved))
        .collect();
    (welded, parent, welded_curved)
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
    if cr2 < 1.0e-22 {
        return None;
    }
    let ab2 = dot(ab, ab);
    let ac2 = dot(ac, ac);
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
    Cause::Local(Box::new(LocalCause {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }))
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

    fn make_boundary(vertices: Vec<[f64; 3]>, faces: Vec<Vec<usize>>) -> Option<LeafBoundary> {
        let parts: Vec<(Vec<usize>, Vec<CarrierClass>)> = faces
            .into_iter()
            .map(|loop_| {
                let carriers = vec![CarrierClass::Line; loop_.len()];
                (loop_, carriers)
            })
            .collect();
        LeafBoundary::from_parts(vertices, parts)
    }

    fn make_table(vertices: Vec<[f64; 3]>, faces: Vec<Vec<usize>>) -> Result<ResultTable, String> {
        let boundary = make_boundary(vertices, faces).ok_or("valid boundary")?;
        let prov: Vec<FaceProvenance> = (0..boundary.faces().len())
            .map(|i| FaceProvenance::new(i as u32, 0, i as u32))
            .collect();
        Ok(ResultTable::from_assembly(None, &boundary, &prov))
    }

    fn box_faces(o: usize) -> Vec<Vec<usize>> {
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

    fn box_verts(x0: f64, y0: f64, z0: f64, s: f64) -> Vec<[f64; 3]> {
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
    fn topology_summary_disjoint_two_boxes_has_chi_4() -> Result<(), String> {
        let mut verts = box_verts(0.0, 0.0, 0.0, 1.0);
        verts.extend(box_verts(5.0, 0.0, 0.0, 1.0));
        let mut faces = box_faces(0);
        faces.extend(box_faces(8));
        let table = make_table(verts, faces)?;
        let topo = table.topology_summary();
        assert_eq!(topo.shells, 2);
        assert_eq!(topo.components, 2);
        assert_eq!(topo.euler_characteristic, 4);
        assert_eq!(topo.normalized_euler_characteristic, 4);
        assert_eq!(topo.open_edges, 0);
        assert_eq!(topo.nonmanifold_edges, 0);
        assert_eq!(topo.pinch_vertices, 0);
        assert_eq!(topo.irregular_vertex_links, 0);
        Ok(())
    }

    #[test]
    fn topology_summary_vertex_touching_two_boxes_reports_pinch_and_both_chis() -> Result<(), String>
    {
        // Box B shares vertex 6 = [1, 1, 1] with Box A.
        let mut verts = box_verts(0.0, 0.0, 0.0, 1.0);
        let b_verts = box_verts(1.0, 1.0, 1.0, 1.0);
        verts.extend_from_slice(&b_verts[1..]); // indices 8..15 correspond to b_verts[1..8]
        let remap = |i: usize| if i == 0 { 6 } else { 7 + i };
        let mut faces = box_faces(0);
        for f in box_faces(0) {
            faces.push(f.into_iter().map(remap).collect());
        }
        let table = make_table(verts, faces)?;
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
        Ok(())
    }

    #[test]
    fn topology_summary_single_shell_pinched_sphere_has_chi_1_norm_2_and_pinch_1(
    ) -> Result<(), String> {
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
        let table = make_table(verts, faces)?;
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
        Ok(())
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
}

#[cfg(test)]
mod sliver_crescent_tests {
    use super::*;

    fn rodrigues_matrix(axis: [f64; 3], angle: f64) -> [[f64; 3]; 3] {
        let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        let u = [axis[0] / len, axis[1] / len, axis[2] / len];
        let (s, c) = angle.sin_cos();
        let omc = 1.0 - c;
        [
            [
                c + u[0] * u[0] * omc,
                u[0] * u[1] * omc - u[2] * s,
                u[0] * u[2] * omc + u[1] * s,
            ],
            [
                u[1] * u[0] * omc + u[2] * s,
                c + u[1] * u[1] * omc,
                u[1] * u[2] * omc - u[0] * s,
            ],
            [
                u[2] * u[0] * omc - u[1] * s,
                u[2] * u[1] * omc + u[0] * s,
                c + u[2] * u[2] * omc,
            ],
        ]
    }

    fn rot_vec(v: [f64; 3], r: &[[f64; 3]; 3]) -> [f64; 3] {
        [
            r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
            r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
            r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
        ]
    }

    fn xform_pt(p: [f64; 3], r: &[[f64; 3]; 3], t: [f64; 3]) -> [f64; 3] {
        add(rot_vec(p, r), t)
    }

    fn xform_net(net: &RationalNet, r: &[[f64; 3]; 3], t: [f64; 3]) -> Option<RationalNet> {
        let (du, dv) = net.degrees();
        let pts: Vec<[f64; 3]> = net.points().iter().map(|&p| xform_pt(p, r, t)).collect();
        RationalNet::from_parts(
            du,
            dv,
            net.knots_u().to_vec(),
            net.knots_v().to_vec(),
            pts,
            net.weights().to_vec(),
            net.loop_uv().to_vec(),
        )
    }

    fn xform_carrier(carrier: &FaceCarrier, r: &[[f64; 3]; 3], t: [f64; 3]) -> Option<FaceCarrier> {
        match carrier {
            FaceCarrier::Plane { origin, normal, .. } => {
                let n = rot_vec(*normal, r);
                let (u_axis, v_axis) = plane_basis(n);
                Some(FaceCarrier::Plane {
                    origin: xform_pt(*origin, r, t),
                    normal: n,
                    u_axis,
                    v_axis,
                })
            }
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                outward_radial,
                net,
            } => Some(FaceCarrier::Cylinder {
                origin: xform_pt(*origin, r, t),
                axis: rot_vec(*axis, r),
                radius: *radius,
                outward_radial: *outward_radial,
                net: match net {
                    Some(n) => Some(xform_net(n, r, t)?),
                    None => None,
                },
            }),
            other => Some(other.clone()),
        }
    }

    fn quarter_cyl_net(
        p0: [f64; 2],
        p1: [f64; 2],
        p2: [f64; 2],
        z_lo: f64,
        z_hi: f64,
        w_mid: f64,
        loop_uv: Vec<[f64; 2]>,
    ) -> Option<RationalNet> {
        let ctrl_xy = [p0, p1, p2];
        let mut points = Vec::with_capacity(6);
        let mut weights = Vec::with_capacity(6);
        for &z in &[z_lo, z_hi] {
            for (iu, xy) in ctrl_xy.iter().enumerate() {
                points.push([xy[0], xy[1], z]);
                weights.push(if iu == 1 { w_mid } else { 1.0 });
            }
        }
        RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            points,
            weights,
            loop_uv,
        )
    }

    #[test]
    fn sliver_3quarter_crescent_replace_faces_far_rot_preserves_caps_and_volume(
    ) -> Result<(), String> {
        let r = 3.0_f64;
        let sagitta = 1.0e-6_f64; // H-3: sliver chord sagitta (r=3, s=1e-6)
        let h = 10.0_f64;
        let z_lo = -0.5 * h;
        let z_hi = 0.5 * h;
        let x_wall = r - sagitta;
        let theta_max = (x_wall / r).acos();
        let y_half = r * theta_max.sin();

        let verts = vec![
            [x_wall, -y_half, z_lo], // 0: A
            [r, 0.0, z_lo],          // 1: M (quarter-cylinder seam)
            [x_wall, y_half, z_lo],  // 2: B
            [x_wall, -y_half, z_hi], // 3: A'
            [r, 0.0, z_hi],          // 4: M' (quarter-cylinder seam)
            [x_wall, y_half, z_hi],  // 5: B'
        ];

        let w_mid = std::f64::consts::FRAC_1_SQRT_2;
        let ratio = x_wall / y_half;
        let b_quad = w_mid * 2.0 * (1.0 - ratio);
        let s_root = 0.5 * (-b_quad + (b_quad * b_quad + 4.0 * ratio).sqrt());
        let u_neg = s_root / (1.0 + s_root);
        let u_pos = 1.0 - u_neg;

        let net_neg = quarter_cyl_net(
            [0.0, -r],
            [r, -r],
            [r, 0.0],
            z_lo,
            z_hi,
            w_mid,
            vec![[u_neg, 0.0], [1.0, 0.0], [1.0, 1.0], [u_neg, 1.0]],
        )
        .ok_or_else(|| "failed to build negative quarter cylinder net".to_string())?;
        let net_pos = quarter_cyl_net(
            [r, 0.0],
            [r, r],
            [0.0, r],
            z_lo,
            z_hi,
            w_mid,
            vec![[0.0, 0.0], [u_pos, 0.0], [u_pos, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| "failed to build positive quarter cylinder net".to_string())?;

        let planar_input = |lp: Vec<usize>| LeafFaceInput {
            carriers: vec![CarrierClass::Line; lp.len()],
            loop_: lp,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let cyl_input = |lp: Vec<usize>, uv: Vec<[f64; 2]>, net: RationalNet| LeafFaceInput {
            loop_: lp,
            carriers: vec![
                CarrierClass::Conic,
                CarrierClass::Line,
                CarrierClass::Conic,
                CarrierClass::Line,
            ],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: Some(net),
            outer_uv: uv,
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };

        let boundary = LeafBoundary::from_face_inputs(
            verts,
            vec![
                planar_input(vec![0, 2, 1]),    // bot_cap [A, B, M]
                planar_input(vec![3, 4, 5]),    // top_cap [A', M', B']
                planar_input(vec![0, 3, 5, 2]), // flat_wall [A, A', B', B]
                cyl_input(
                    vec![0, 1, 4, 3],
                    vec![[u_neg, 0.0], [1.0, 0.0], [1.0, 1.0], [u_neg, 1.0]],
                    net_neg,
                ),
                cyl_input(
                    vec![1, 2, 5, 4],
                    vec![[0.0, 0.0], [u_pos, 0.0], [u_pos, 1.0], [0.0, 1.0]],
                    net_pos,
                ),
            ],
        )
        .ok_or_else(|| "sliver crescent boundary failed".to_string())?;

        let local = ResultTable::from_assembly(None, &boundary, &[]);
        assert_eq!(local.faces().len(), 5);
        let local_topo = local.topology_summary();
        assert_eq!(local_topo.open_edges, 0);
        assert_eq!(local_topo.nonmanifold_edges, 0);

        let exact_ref = h * (r * r * theta_max - x_wall * y_half);
        let (local_vol, local_area) = local.exact_volume_and_area();
        let local_rel = (local_vol - exact_ref).abs() / exact_ref;
        let tight_rel = 1.0e-8_f64; // H-3: dimensionless closed-form sliver volume check
        if local_rel > tight_rel {
            return Err(format!(
                "local volume mismatch: got={local_vol:.16e} ref={exact_ref:.16e} rel={local_rel:.3e}"
            ));
        }

        let rot = rodrigues_matrix([0.3, -0.7, 0.6], 0.73);
        let far = [1234.5678, -2345.6789, 3456.7891];
        let far_verts: Vec<[f64; 3]> = local
            .vertices()
            .iter()
            .map(|v| xform_pt(v.point, &rot, far))
            .collect();
        let mut removed = BTreeSet::new();
        let mut far_specs = Vec::with_capacity(local.faces().len());
        for (fi, face) in local.faces().iter().enumerate() {
            removed.insert(fi);
            let carrier = xform_carrier(&face.carrier, &rot, far)
                .ok_or_else(|| "carrier rigid transform failed".to_string())?;
            far_specs.push(FacePatchSpec {
                id: face.id,
                group_id: face.group_id,
                carrier,
                outer: face.outer.clone(),
                holes: face.holes.clone(),
                provenance: face.provenance,
            });
        }

        assert!(
            !is_vanishing_face(&far_verts, &far_specs[0]),
            "bottom crescent cap at far_rot must not vanish"
        );
        assert!(
            !is_vanishing_face(&far_verts, &far_specs[1]),
            "top crescent cap at far_rot must not vanish"
        );

        let (r_dir, cyl_axis) = match (&far_specs[2].carrier, &far_specs[3].carrier) {
            (FaceCarrier::Plane { normal, .. }, FaceCarrier::Cylinder { axis, .. }) => {
                (neg(*normal), *axis)
            }
            _ => return Err("unexpected carrier variants in far_specs".to_string()),
        };
        let mid_bot = scale(add(far_verts[0], far_verts[2]), 0.5);
        let mid_top = scale(add(far_verts[3], far_verts[5]), 0.5);
        let s_bot = dot(sub(far_verts[1], mid_bot), r_dir);
        let s_top = dot(sub(far_verts[4], mid_top), r_dir);
        let s_cap_q = 0.5 * (s_bot + s_top);
        let h_quant = (dot(sub(far_verts[3], far_verts[0]), cyl_axis)
            + dot(sub(far_verts[4], far_verts[1]), cyl_axis)
            + dot(sub(far_verts[5], far_verts[2]), cyl_axis))
            / 3.0;
        let theta_quant = ((r - s_cap_q) / r).acos();
        let far_exact_quant =
            h_quant * (r * r * theta_quant - (r - s_cap_q) * r * theta_quant.sin());

        let far_table = local
            .replace_faces(far_verts, &removed, far_specs)
            .map_err(|e| format!("far_rot replace_faces failed: {e:?}"))?;
        assert_eq!(far_table.faces().len(), 5);
        let far_topo = far_table.topology_summary();
        assert_eq!(far_topo.open_edges, 0);
        assert_eq!(far_topo.nonmanifold_edges, 0);

        let (far_vol, far_area) = far_table.exact_volume_and_area();
        let far_quant_rel = (far_vol - far_exact_quant).abs() / far_exact_quant;
        // Independent per-vertex f64 rounding at FAR ~ 3457 creates top/bottom sagitta twist
        // and midpoint radial offset (1.1e-8..5.1e-8 spread across chart evaluations). // H-3: test note
        let far_quant_tol = 1.0e-7_f64; // H-3: dimensionless per-vertex ULP twist bound at FAR
        if far_quant_rel > far_quant_tol {
            return Err(format!(
                "far_rot quantized volume mismatch: got={far_vol:.16e} quant={far_exact_quant:.16e} rel={far_quant_rel:.3e}"
            ));
        }
        let far_vol_rel = (far_vol - exact_ref).abs() / exact_ref;
        let far_ref_tol = 5.0e-7_f64; // H-3: dimensionless IEEE-754 input ULP bound over 1e-6 sagitta at FAR
        if far_vol_rel > far_ref_tol {
            return Err(format!(
                "far_rot reference volume mismatch: got={far_vol:.16e} ref={exact_ref:.16e} rel={far_vol_rel:.3e}"
            ));
        }
        let far_area_rel = (far_area - local_area).abs() / local_area;
        if far_area_rel > tight_rel {
            return Err(format!(
                "far_rot area mismatch: got={far_area:.16e} local={local_area:.16e} rel={far_area_rel:.3e}"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod cylinder_sliver_tests {
    use super::super::nary::{CarrierClass, LeafBoundary};
    use super::*;

    fn apply_far_rot(p: [f64; 3]) -> [f64; 3] {
        // Orthogonal rigid transform (~3.5e3 translation) matching adversarial suite pattern.
        let r = [[0.36, 0.48, -0.8], [-0.8, 0.60, 0.0], [0.48, 0.64, 0.6]];
        [
            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + 2100.0,
            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] - 1750.0,
            r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + 2200.0,
        ]
    }

    fn wedge_volume_with_center(center_xy: f64, far_rot: bool) -> Result<(f64, f64), String> {
        let radius = 3.0_f64;
        let offset = center_xy - 5.0;
        let rad_diff = ((radius - offset) * (radius + offset)).sqrt();
        let wall_coord = center_xy - rad_diff;
        let raw_verts = [
            [5.0, 5.0, -5.0],
            [5.0, wall_coord, -5.0],
            [wall_coord, 5.0, -5.0],
            [5.0, 5.0, 5.0],
            [5.0, wall_coord, 5.0],
            [wall_coord, 5.0, 5.0],
        ];
        let mut center_bot = [center_xy, center_xy, -5.0];
        let mut cyl_origin = [center_xy, center_xy, 0.0];
        let mut z_axis = [0.0, 0.0, 1.0];
        let verts: Vec<[f64; 3]> = if far_rot {
            let p0 = apply_far_rot([0.0, 0.0, 0.0]);
            let p1 = apply_far_rot(z_axis);
            z_axis = normalize(sub(p1, p0)).ok_or_else(|| "axis normalize failed".to_string())?;
            center_bot = apply_far_rot(center_bot);
            cyl_origin = apply_far_rot(cyl_origin);
            raw_verts.iter().copied().map(apply_far_rot).collect()
        } else {
            raw_verts.to_vec()
        };

        let parts = vec![
            (
                vec![0, 1, 2],
                vec![CarrierClass::Line, CarrierClass::Circle, CarrierClass::Line],
            ),
            (
                vec![3, 5, 4],
                vec![CarrierClass::Line, CarrierClass::Circle, CarrierClass::Line],
            ),
            (vec![0, 3, 4, 1], vec![CarrierClass::Line; 4]),
            (vec![0, 2, 5, 3], vec![CarrierClass::Line; 4]),
            (
                vec![1, 4, 5, 2],
                vec![
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                ],
            ),
        ];
        let bnd = LeafBoundary::from_parts(verts.clone(), parts)
            .ok_or_else(|| "wedge boundary failed".to_string())?;
        let mut table = ResultTable::from_assembly(None, &bnd, &[]);
        table
            .faces
            .get_mut(4)
            .ok_or_else(|| "missing cylinder face".to_string())?
            .carrier = FaceCarrier::Cylinder {
            origin: cyl_origin,
            axis: z_axis,
            radius,
            outward_radial: true,
            net: None,
        };
        for e in &mut table.edges {
            let (a, b) = match e.chain.as_slice() {
                &[va, vb] => Some((va, vb)),
                _ => None,
            }
            .ok_or_else(|| "unexpected edge chain len".to_string())?;
            let is_arc = (a == 1 && b == 2)
                || (a == 2 && b == 1)
                || (a == 4 && b == 5)
                || (a == 5 && b == 4);
            if is_arc {
                let start = verts[a];
                let end = verts[b];
                let along = dot(sub(start, center_bot), z_axis);
                let c_plane = add(center_bot, scale(z_axis, along));
                let u = sub(start, c_plane);
                let v = sub(end, c_plane);
                let arc_axis = if dot(cross(u, v), z_axis) >= 0.0 {
                    z_axis
                } else {
                    neg(z_axis)
                };
                e.carrier = EdgeCarrier::Circle {
                    center: c_plane,
                    axis: arc_axis,
                    radius,
                    start,
                    end,
                    periodic: false,
                };
            }
        }
        let s = rad_diff - offset;
        let chord = std::f64::consts::SQRT_2 * s;
        let ang = 2.0 * (0.5 * chord / radius).asin();
        let exact_tri = 0.5 * s * s;
        let exact_seg = 0.5 * radius * radius * (ang - ang.sin());
        let exact_vol = 10.0 * (exact_tri + exact_seg);
        let (vol, _area) = table.exact_volume_and_area();
        Ok((vol, exact_vol))
    }

    #[test]
    fn corner_tangent_cylinder_sliver_accurate_and_transform_invariant() -> Result<(), String> {
        const DELTA: f64 = 1.0e-6; // H-3: test fixture radial penetration
        const ID_REL_TOL: f64 = 1.0e-8; // H-3: dimensionless relative volume tolerance at id
                                        // At FAR ~ 2200, IEEE-754 coordinate rounding over DELTA yields ~4e-7 input quantization (H-3).
        const FAR_REL_TOL: f64 = 1.0e-6; // H-3: dimensionless IEEE-754 input ULP bound at FAR
        let c_rs = 5.0 + (3.0 - DELTA) / std::f64::consts::SQRT_2;
        let c_py = (5.0 + 3.0 / std::f64::consts::SQRT_2) + (-DELTA) / std::f64::consts::SQRT_2;
        for c in [c_rs, c_py] {
            let (vol_id, exact) = wedge_volume_with_center(c, false)?;
            let (vol_far, _) = wedge_volume_with_center(c, true)?;
            let rel_id = (vol_id - exact).abs() / exact;
            let rel_far = (vol_far - exact).abs() / exact;
            let inv_rel = (vol_id - vol_far).abs() / exact;
            assert!(
                rel_id < ID_REL_TOL && rel_far < FAR_REL_TOL && inv_rel < FAR_REL_TOL,
                "c={c:.16}: exact={exact:.15e} id={vol_id:.15e} ({rel_id:.2e}) far={vol_far:.15e} ({rel_far:.2e}) inv={inv_rel:.2e}"
            );
        }
        Ok(())
    }

    #[test]
    fn assign_smooth_face_groups_unifies_same_leaf_coplanar_planes_and_separates_cross_leaf(
    ) -> Result<(), String> {
        let verts = vec![
            [0.0, 0.0, 0.0], // 0
            [1.0, 0.0, 0.0], // 1
            [2.0, 0.0, 0.0], // 2
            [2.0, 1.0, 0.0], // 3
            [1.0, 1.0, 0.0], // 4
            [0.0, 1.0, 0.0], // 5
            [0.0, 0.0, 1.0], // 6
            [1.0, 0.0, 1.0], // 7
            [2.0, 0.0, 1.0], // 8
            [2.0, 1.0, 1.0], // 9
            [1.0, 1.0, 1.0], // 10
            [0.0, 1.0, 1.0], // 11
        ];
        let faces = vec![
            (vec![6, 7, 10, 11], vec![CarrierClass::Line; 4]), // 0: top-left
            (vec![7, 8, 9, 10], vec![CarrierClass::Line; 4]),  // 1: top-right
            (vec![0, 5, 4, 3, 2, 1], vec![CarrierClass::Line; 6]), // 2: bottom
            (vec![0, 1, 7, 6], vec![CarrierClass::Line; 4]),   // 3: front-left
            (vec![1, 2, 8, 7], vec![CarrierClass::Line; 4]),   // 4: front-right
            (vec![2, 3, 9, 8], vec![CarrierClass::Line; 4]),   // 5: right
            (vec![3, 4, 10, 9], vec![CarrierClass::Line; 4]),  // 6: back-right
            (vec![4, 5, 11, 10], vec![CarrierClass::Line; 4]), // 7: back-left
            (vec![5, 0, 6, 11], vec![CarrierClass::Line; 4]),  // 8: left
        ];
        let bnd = LeafBoundary::from_parts(verts, faces)
            .ok_or_else(|| "split-top prism boundary invalid".to_string())?;
        let top_plane = FaceCarrier::Plane {
            origin: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        };
        let mut carriers = vec![FaceCarrier::Faceted; 9];
        carriers[0] = top_plane.clone();
        carriers[1] = top_plane;
        let face_ids: Vec<FaceId> = (1..=9).map(FaceId).collect();

        // Coplanar patches from the same leaf unify into one logical group_id.
        let same_leaf_sources = vec![Some(0); 9];
        let same_groups = assign_smooth_face_groups(
            bnd.faces(),
            bnd.vertices(),
            &carriers,
            &face_ids,
            &same_leaf_sources,
            2.0,
        );
        assert_eq!(same_groups[0], FaceId(1));
        assert_eq!(same_groups[1], same_groups[0]);

        // Coplanar patches from distinct leaves or without source leaf stay distinct.
        let cross_leaf_sources = vec![
            Some(0),
            Some(1),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
        ];
        let cross_groups = assign_smooth_face_groups(
            bnd.faces(),
            bnd.vertices(),
            &carriers,
            &face_ids,
            &cross_leaf_sources,
            2.0,
        );
        assert_eq!(cross_groups[0], FaceId(1));
        assert_eq!(cross_groups[1], FaceId(2));

        // Same-leaf planar patches that are NOT coplanar also stay distinct.
        carriers[1] = FaceCarrier::Plane {
            origin: [0.0, 0.0, 2.0],
            normal: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
        };
        let offset_groups = assign_smooth_face_groups(
            bnd.faces(),
            bnd.vertices(),
            &carriers,
            &face_ids,
            &same_leaf_sources,
            2.0,
        );
        assert_eq!(offset_groups[0], FaceId(1));
        assert_eq!(offset_groups[1], FaceId(2));
        Ok(())
    }

    #[test]
    fn collapse_vanishing_faces_keeps_curved_edge_planar_caps_and_drops_planar_slivers() {
        let r = 5.0_f64;
        let x_chord = 4.99_f64;
        let y_half = (r * r - x_chord * x_chord).sqrt();
        let pool = vec![
            [x_chord, -y_half, 0.0], // 0: A (bottom)
            [x_chord, 0.0, 0.0],     // 1: M (collinear midpoint on chord)
            [x_chord, y_half, 0.0],  // 2: B (bottom)
            [x_chord, -y_half, 1.0], // 3: A' (top)
            [x_chord, y_half, 1.0],  // 4: B' (top)
            [0.0, 0.0, 0.0],         // 5: far planar point
            [0.0, 1.0, 0.0],         // 6: far planar point
            [0.0, 0.5, 0.0],         // 7: collinear midpoint on planar sliver
        ];
        let plane_z = |origin_z: f64| {
            let normal = [0.0, 0.0, 1.0];
            let (u_axis, v_axis) = plane_basis(normal);
            FaceCarrier::Plane {
                origin: [0.0, 0.0, origin_z],
                normal,
                u_axis,
                v_axis,
            }
        };
        let cyl = FaceCarrier::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: r,
            outward_radial: true,
            net: None,
        };
        let make_spec = |id: u64, carrier: FaceCarrier, outer: Vec<usize>| FacePatchSpec {
            id: FaceId(id),
            group_id: FaceId(id),
            carrier,
            outer,
            holes: Vec::new(),
            provenance: None,
        };

        // 1. 2-vertex planar cap sharing curved edge (3, 4) with cylinder -> KEPT.
        let cap_2gon = make_spec(10, plane_z(1.0), vec![3, 4]);
        // 2. Collinear 3-vertex planar cap sharing curved edge (2, 0) with cylinder -> KEPT.
        let cap_collinear = make_spec(11, plane_z(0.0), vec![0, 1, 2]);
        // 3. Adjacent cylinder wall (curved top/bottom arcs, straight rulings (0,3) and (2,4)).
        let cyl_wall = make_spec(12, cyl, vec![0, 2, 4, 3]);
        // 4. Truly planar vanishing sliver (bounded only by planes) -> COLLAPSED.
        let planar_sliver = make_spec(13, plane_z(0.0), vec![5, 7, 6]);
        // 5. Planar sliver sharing only a straight cylinder ruling (0, 3) -> COLLAPSED.
        let ruling_sliver = make_spec(14, plane_z(0.0), vec![0, 3]);

        let (kept, _, _) = collapse_vanishing_faces(
            &pool,
            vec![
                cap_2gon,
                cap_collinear,
                cyl_wall,
                planar_sliver,
                ruling_sliver,
            ],
            &BTreeSet::new(),
        );
        let kept_ids: Vec<u64> = kept.iter().map(|f| f.id.0).collect();
        assert_eq!(kept_ids, vec![10, 11, 12]);
    }
}
