//! BG-INV-102: vertex link is a single cycle (§1.1 invariant 2).
//!
//! Wraps `Shell::singular_vertices()` in the evidence algebra. The single-cycle
//! conclusion is valid only on a closed shell; this checker establishes that
//! precondition itself (via `Shell::shell_condition()`) before certifying, so
//! an open shell is refused with `Refusal::NumericallyUnresolved` rather than
//! over-certified.

use crate::shell::ShellCondition;
use crate::Shell;
use truck_base::evidence::{
    Budget, Certificate, Certified, ContradictionWitness, Margin, Method, Modulus, Outcome, Prop,
    PropMap, Refusal, Truth, UnresolvedWitness,
};

/// BG-INV-102: vertex link is a single cycle (§1.1 invariant 2).
///
/// Wraps `Shell::singular_vertices()`. The single-cycle conclusion is
/// valid only on a closed shell: `singular_vertices` tests link
/// CONNECTIVITY, and the "every link node has degree 2" step comes from
/// coedge pairing (BG-INV-101). This checker establishes the closure
/// precondition itself before certifying — an open shell is refused with
/// `Refusal::NumericallyUnresolved` and never over-certified.
/// Localisation: the violating vertices are `singular_vertices()`'s own
/// return value.
///
/// # Examples
/// ```
/// use truck_topology::*;
///
/// // A closed tetrahedron: every edge is shared by two faces of opposite
/// // sense, and every vertex link is a single cycle.
/// let v = Vertex::news(&[(); 4]);
/// let edge = [
///     Edge::new(&v[0], &v[1], ()),
///     Edge::new(&v[0], &v[2], ()),
///     Edge::new(&v[0], &v[3], ()),
///     Edge::new(&v[1], &v[2], ()),
///     Edge::new(&v[2], &v[3], ()),
///     Edge::new(&v[1], &v[3], ()),
/// ];
/// let wire = vec![
///     wire![&edge[0], &edge[3], &edge[1].inverse()],
///     wire![&edge[0].inverse(), &edge[2], &edge[5].inverse()],
///     wire![&edge[1], &edge[4], &edge[2].inverse()],
///     wire![&edge[3].inverse(), &edge[5], &edge[4].inverse()],
/// ];
/// let shell: Shell<_, _, _> = wire
///     .into_iter()
///     .map(|w| Face::new(vec![w], ()))
///     .collect();
/// assert!(truck_topology::invariants::vertex_link::check(&shell).is_ok());
/// ```
pub fn check<P, C, S>(shell: &Shell<P, C, S>) -> Outcome<()> {
    if shell.shell_condition() != ShellCondition::Closed {
        return Err(Refusal::NumericallyUnresolved {
            spent: Budget::new(0, 0, 0),
            witness: UnresolvedWitness::UncertifiedContainment,
        });
    }
    if shell.singular_vertices().is_empty() {
        let mut props = PropMap::new();
        props.set(Prop::VertexLink, Truth::True);
        Ok(Certified::new(
            (),
            Certificate {
                props,
                method: Method::None,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    } else {
        Err(Refusal::Contradictory(ContradictionWitness {
            prop: Prop::VertexLink,
            left: Truth::True,
            right: Truth::False,
        }))
    }
}

#[cfg(test)]
mod tests {
    #![deny(clippy::unwrap_used)]

    use super::*;
    use crate::*;

    /// A genuinely closed manifold witness: the tetrahedron. Each edge is used
    /// by exactly two faces of opposite sense and each face reuses no edge id.
    fn closed_tetrahedron_shell() -> Shell<(), (), ()> {
        let [v0, v1, v2, v3] = [(); 4].map(|()| Vertex::new(()));
        let [e0, e1, e2, e3, e4, e5] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v0, &v2, ()),
            Edge::new(&v0, &v3, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v2, &v3, ()),
            Edge::new(&v1, &v3, ()),
        ];
        let wire = vec![
            wire![&e0, &e3, &e1.inverse()],
            wire![&e0.inverse(), &e2, &e5.inverse()],
            wire![&e1, &e4, &e2.inverse()],
            wire![&e3.inverse(), &e5, &e4.inverse()],
        ];
        let shell: Shell<_, _, _> = wire.into_iter().map(|w| Face::new(vec![w], ())).collect();
        assert_eq!(shell.shell_condition(), ShellCondition::Closed);
        shell
    }

    #[test]
    fn vertex_link_regular_shell_holds() {
        // A closed tetrahedron: every vertex link is a single cycle.
        let shell = closed_tetrahedron_shell();
        assert!(shell.singular_vertices().is_empty());
        let outcome = check(&shell);
        assert!(
            matches!(&outcome, Ok(Certified { value: (), .. })),
            "closed shell must certify a hold, got {outcome:?}"
        );
        if let Ok(Certified { cert, .. }) = &outcome {
            assert_eq!(cert.props.get(Prop::VertexLink), Truth::True);
        }
    }

    #[test]
    fn vertex_link_singular_vertex_violates() {
        // The closed-and-connected singular witness from singular_vertices'
        // doctest: v[0] is the vertex whose link is not a single cycle.
        let [v0, v1, v2, v3, v4, v5, v6] = [(); 7].map(|()| Vertex::new(()));
        let [e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11] = [
            Edge::new(&v0, &v1, ()), // 0
            Edge::new(&v0, &v2, ()), // 1
            Edge::new(&v0, &v3, ()), // 2
            Edge::new(&v1, &v2, ()), // 3
            Edge::new(&v2, &v3, ()), // 4
            Edge::new(&v3, &v1, ()), // 5
            Edge::new(&v0, &v4, ()), // 6
            Edge::new(&v0, &v5, ()), // 7
            Edge::new(&v0, &v6, ()), // 8
            Edge::new(&v4, &v5, ()), // 9
            Edge::new(&v5, &v6, ()), // 10
            Edge::new(&v6, &v4, ()), // 11
        ];
        let wire = vec![
            wire![&e0.inverse(), &e1, &e3.inverse()],
            wire![&e1.inverse(), &e2, &e4.inverse()],
            wire![&e2.inverse(), &e0, &e5.inverse()],
            wire![&e3, &e4, &e5],
            wire![&e6.inverse(), &e7, &e9.inverse()],
            wire![&e7.inverse(), &e8, &e10.inverse()],
            wire![&e8.inverse(), &e6, &e11.inverse()],
            wire![&e9, &e10, &e11],
        ];
        let shell: Shell<_, _, _> = wire.into_iter().map(|w| Face::new(vec![w], ())).collect();
        assert_eq!(shell.singular_vertices(), vec![v0]);
        let outcome = check(&shell);
        assert!(
            matches!(
                &outcome,
                Err(Refusal::Contradictory(w))
                    if w.prop == Prop::VertexLink
                        && w.left == Truth::True
                        && w.right == Truth::False
            ),
            "singular shell must refuse the vertex-link claim, got {outcome:?}"
        );
    }

    #[test]
    fn vertex_link_documented_dependency_on_closed() {
        // This is the documented closed-precondition dependency, now enforced:
        // a single closed triangular wire as one face is OPEN (every edge used
        // once, no opposite-sense partner), every vertex link is a connected
        // path of two edges rather than a cycle, and `singular_vertices` is
        // empty. The S^1 single-cycle proposition is NOT certified off a
        // closed shell, so the checker refuses instead of over-certifying.
        let [v0, v1, v2] = [(); 3].map(|()| Vertex::new(()));
        let [e0, e1, e2] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v2, &v0, ()),
        ];
        let shell: Shell<_, _, _> = vec![Face::new(vec![wire![&e0, &e1, &e2]], ())]
            .into_iter()
            .collect();
        assert!(shell.singular_vertices().is_empty());
        assert!(matches!(
            check(&shell),
            Err(Refusal::NumericallyUnresolved { .. })
        ));
    }

    #[test]
    fn vertex_link_open_shell_refuses() {
        // The open single triangle: three edges, one face, every vertex link
        // is a connected path of two edges rather than a cycle. The closure
        // precondition is not established, so the checker must refuse.
        let [v0, v1, v2] = [(); 3].map(|()| Vertex::new(()));
        let [e0, e1, e2] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v2, &v0, ()),
        ];
        let shell: Shell<_, _, _> = vec![Face::new(vec![wire![&e0, &e1, &e2]], ())]
            .into_iter()
            .collect();
        assert_ne!(shell.shell_condition(), ShellCondition::Closed);
        let outcome = check(&shell);
        assert!(
            matches!(&outcome, Err(Refusal::NumericallyUnresolved { .. })),
            "open shell must refuse the vertex-link claim, got {outcome:?}"
        );
    }

    #[test]
    fn vertex_link_certificate_names_the_invariant() {
        // The holds certificate claims ONLY its own property: the vertex-link
        // claim is True, coedge pairing (BG-INV-101's invariant) stays
        // Unknown, and the certificate is the structural empty shape.
        let shell = closed_tetrahedron_shell();
        let outcome = check(&shell);
        assert!(
            matches!(&outcome, Ok(Certified { value: (), .. })),
            "closed shell must certify a hold, got {outcome:?}"
        );
        if let Ok(Certified { cert, .. }) = &outcome {
            assert_eq!(cert.method, Method::None);
            assert_eq!(cert.budget_left, Budget::new(0, 0, 0));
            assert_eq!(cert.props.get(Prop::VertexLink), Truth::True);
            assert_eq!(cert.props.get(Prop::CoedgePairing), Truth::Unknown);
        }
    }
}
