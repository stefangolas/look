//! BG-INV-101: coedge pairing (§1.1 invariant 1).
//!
//! Every non-degenerate edge of a solid boundary is shared by exactly two
//! faces of opposite sense. Wraps the [`ShellCondition`] machinery in the
//! evidence algebra: [`Shell::shell_condition`] returning `Closed` certifies
//! the pairing; `Irregular` (some edge in more than two faces), `Regular`
//! (some pair same-sense) and `Oriented` (some edge in fewer than two faces —
//! an open boundary) all violate it. The "declared even number" and "declared
//! 1" clauses are the caller's assertion about open boundaries; they cannot
//! be checked from the shell alone and are out of scope until a topology
//! carries the declaration.

use crate::shell::ShellCondition;
use crate::Shell;
use truck_base::evidence::{
    Budget, Certificate, Certified, ContradictionWitness, Margin, Method, Modulus, Outcome, Prop,
    PropMap, Refusal, Truth,
};

/// BG-INV-101: coedge pairing (§1.1 invariant 1) — every edge of a solid
/// boundary is shared by exactly two faces of opposite sense.
///
/// Wraps `Shell::shell_condition()`: `Closed` holds; `Irregular` (some
/// edge in more than two faces), `Regular` (some pair same-sense) and
/// `Oriented` (some edge in fewer than two faces — an open boundary)
/// all violate the pairing. The "declared even number" and "declared 1"
/// clauses of the invariant are the CALLER's assertion about open
/// boundaries; they cannot be checked from the shell alone and are out
/// of scope until a topology carries the declaration. Localise a
/// violation with the shell's own `edge_iter` — the Boundaries pass in
/// `shell.rs` is the reference grouping.
///
/// ```
/// use truck_topology::*;
/// use truck_topology::invariants::coedge_pairing::check;
///
/// // A two-triangle "pillow" over the same three vertices: the second face
/// // traces the boundary edge-wise inverted, so every edge is used exactly
/// // twice with opposite sense.
/// let v = Vertex::news(&[(); 3]);
/// let e0 = Edge::new(&v[0], &v[1], ());
/// let e1 = Edge::new(&v[1], &v[2], ());
/// let e2 = Edge::new(&v[2], &v[0], ());
/// let shell = Shell::from(vec![
///     Face::new(vec![wire![&e0, &e1, &e2]], ()),
///     Face::new(vec![wire![&e0.inverse(), &e2.inverse(), &e1.inverse()]], ()),
/// ]);
/// assert!(check(&shell).is_ok());
/// ```
pub fn check<P, C, S>(shell: &Shell<P, C, S>) -> Outcome<()> {
    match shell.shell_condition() {
        ShellCondition::Closed => {
            let mut props = PropMap::new();
            props.set(Prop::CoedgePairing, Truth::True);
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
        }
        _ => Err(Refusal::Contradictory(ContradictionWitness {
            prop: Prop::CoedgePairing,
            left: Truth::True,
            right: Truth::False,
        })),
    }
}

#[cfg(test)]
mod tests {
    #![deny(clippy::unwrap_used)]
    use super::*;
    use crate::*;

    /// The `Closed` doctest witness of `ShellCondition::Closed` in
    /// `shell.rs`: the 8-vertex, 12-edge, 6-wire cube construction with
    /// `shell[5].invert()`.
    fn closed_cube_shell() -> Shell<(), (), ()> {
        let [v0, v1, v2, v3, v4, v5, v6, v7] = [(); 8].map(|()| Vertex::new(()));
        let [e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v2, &v3, ()),
            Edge::new(&v3, &v0, ()),
            Edge::new(&v0, &v4, ()),
            Edge::new(&v1, &v5, ()),
            Edge::new(&v2, &v6, ()),
            Edge::new(&v3, &v7, ()),
            Edge::new(&v4, &v5, ()),
            Edge::new(&v5, &v6, ()),
            Edge::new(&v6, &v7, ()),
            Edge::new(&v7, &v4, ()),
        ];
        let wire = vec![
            wire![&e0, &e1, &e2, &e3],
            wire![&e0.inverse(), &e4, &e8, &e5.inverse()],
            wire![&e1.inverse(), &e5, &e9, &e6.inverse()],
            wire![&e2.inverse(), &e6, &e10, &e7.inverse()],
            wire![&e3.inverse(), &e7, &e11, &e4.inverse()],
            wire![&e8, &e9, &e10, &e11],
        ];
        let mut shell: Shell<_, _, _> = wire.into_iter().map(|w| Face::new(vec![w], ())).collect();
        if let Some(face) = shell.get_mut(5) {
            face.invert();
        }
        assert_eq!(shell.shell_condition(), ShellCondition::Closed);
        shell
    }

    #[test]
    fn coedge_pairing_closed_shell_holds() {
        let shell = closed_cube_shell();
        let out = check(&shell);
        assert!(out.is_ok());
        if let Ok(certified) = out {
            assert_eq!(certified.cert.props.get(Prop::CoedgePairing), Truth::True);
        }
    }

    #[test]
    fn coedge_pairing_three_faces_one_edge_violates() {
        let [v0, v1, v2, v3, v4] = [(); 5].map(|()| Vertex::new(()));
        let [e0, e1, e2, e3, e4, e5, e6] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v0, &v2, ()),
            Edge::new(&v0, &v3, ()),
            Edge::new(&v0, &v4, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v1, &v3, ()),
            Edge::new(&v1, &v4, ()),
        ];
        let wire = vec![
            wire![&e0, &e4, &e1.inverse()],
            wire![&e0, &e5, &e2.inverse()],
            wire![&e0, &e6, &e3.inverse()],
        ];
        let shell: Shell<_, _, _> = wire.into_iter().map(|w| Face::new(vec![w], ())).collect();
        assert_eq!(shell.shell_condition(), ShellCondition::Irregular);
        let witness = match check(&shell) {
            Err(Refusal::Contradictory(witness)) => witness,
            other => unreachable!("expected Contradictory, got {other:?}"),
        };
        assert_eq!(witness.prop, Prop::CoedgePairing);
        assert_eq!(witness.left, Truth::True);
        assert_eq!(witness.right, Truth::False);
    }

    #[test]
    fn coedge_pairing_open_boundary_violates() {
        let [v0, v1, v2, v3, v4, v5] = [(); 6].map(|()| Vertex::new(()));
        let [e0, e1, e2, e3, e4, e5, e6, e7, e8] = [
            Edge::new(&v0, &v1, ()),
            Edge::new(&v0, &v2, ()),
            Edge::new(&v1, &v2, ()),
            Edge::new(&v1, &v3, ()),
            Edge::new(&v1, &v4, ()),
            Edge::new(&v2, &v4, ()),
            Edge::new(&v2, &v5, ()),
            Edge::new(&v3, &v4, ()),
            Edge::new(&v4, &v5, ()),
        ];
        let wire = vec![
            wire![&e0, &e2, &e1.inverse()],
            wire![&e3, &e7, &e4.inverse()],
            wire![&e5, &e8, &e6.inverse()],
            wire![&e2.inverse(), &e4, &e5.inverse()],
        ];
        let shell: Shell<_, _, _> = wire.into_iter().map(|w| Face::new(vec![w], ())).collect();
        assert_eq!(shell.shell_condition(), ShellCondition::Oriented);
        let witness = match check(&shell) {
            Err(Refusal::Contradictory(witness)) => witness,
            other => unreachable!("expected Contradictory, got {other:?}"),
        };
        assert_eq!(witness.prop, Prop::CoedgePairing);
        assert_eq!(witness.left, Truth::True);
        assert_eq!(witness.right, Truth::False);
    }

    #[test]
    fn coedge_pairing_certificate_names_the_invariant() {
        let shell = closed_cube_shell();
        let out = check(&shell);
        assert!(out.is_ok());
        if let Ok(certified) = out {
            let cert = &certified.cert;
            assert_eq!(cert.method, Method::None);
            assert_eq!(cert.budget_left, Budget::new(0, 0, 0));
            assert_eq!(cert.props.get(Prop::SoundEnclosure), Truth::Unknown);
        }
    }
}
