//! The recorded circular tube (`SolidSpec::Tube`): its centreline chain, the
//! section frame carried along it, and the exact facts.
//!
//! The section frame is carried exactly: constant along a line piece, turned
//! about the arc axis along an arc piece (for a planar circle this is the
//! rotation-minimizing frame, so the section never twists). The volume is
//! Pappus's: the section area times the centreline length, exact for a tube
//! that does not overlap itself (every arc's centreline radius exceeds the
//! section radius, and distant pieces stay apart).

use super::{Refusal, TubePiece};

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

fn unit3(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = len3(a);
    (l > 0.0 && l.is_finite()).then(|| scale3(a, 1.0 / l))
}

/// The direction `v` turned by `angle` about the unit `axis` (Rodrigues).
pub(crate) fn tube_rotate(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    let kxv = cross3(axis, v);
    let kv = dot3(axis, v);
    [
        v[0] * c + kxv[0] * s + axis[0] * kv * (1.0 - c),
        v[1] * c + kxv[1] * s + axis[1] * kv * (1.0 - c),
        v[2] * c + kxv[2] * s + axis[2] * kv * (1.0 - c),
    ]
}

/// One section frame on the centreline: origin, unit tangent, and the two
/// in-plane unit directions (`ay = tangent x ax`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TubeFrame {
    pub(crate) o: [f64; 3],
    pub(crate) t: [f64; 3],
    pub(crate) ax: [f64; 3],
    pub(crate) ay: [f64; 3],
}

impl TubeFrame {
    /// The section point at angle `theta`.
    pub(crate) fn point(&self, radius: f64, theta: f64) -> [f64; 3] {
        let (s, c) = theta.sin_cos();
        add3(
            self.o,
            add3(scale3(self.ax, radius * c), scale3(self.ay, radius * s)),
        )
    }

    /// The frame moved by the rigid turn `angle` about the axis through
    /// `center` along `normal`.
    pub(crate) fn turned(&self, center: [f64; 3], normal: [f64; 3], angle: f64) -> TubeFrame {
        TubeFrame {
            o: add3(center, tube_rotate(sub3(self.o, center), normal, angle)),
            t: tube_rotate(self.t, normal, angle),
            ax: tube_rotate(self.ax, normal, angle),
            ay: tube_rotate(self.ay, normal, angle),
        }
    }
}

/// The start and end tangent and points of one piece.
fn piece_ends(piece: &TubePiece) -> Option<([f64; 3], [f64; 3], [f64; 3], [f64; 3])> {
    match piece {
        TubePiece::Line { a, b } => {
            let d = unit3(sub3(*b, *a))?;
            Some((*a, d, *b, d))
        }
        TubePiece::Arc {
            center,
            normal,
            x0,
            rho,
            angle,
        } => {
            let y0 = cross3(*normal, *x0);
            let p0 = add3(*center, scale3(*x0, *rho));
            let p1 = add3(*center, tube_rotate(scale3(*x0, *rho), *normal, *angle));
            Some((p0, y0, p1, tube_rotate(y0, *normal, *angle)))
        }
    }
}

/// Validates a tube record: a positive radius, unit axes, a chain whose
/// pieces join end to start with equal tangents (G1), arcs turning by less
/// than a full turn with centreline radius above the section radius, and a
/// reference direction normal to the start tangent. Returns the start frame.
pub(crate) fn tube_start_frame(
    radius: f64,
    axes: TubeAxes,
    pieces: &[TubePiece],
) -> Result<TubeFrame, String> {
    if !(radius > 0.0 && radius.is_finite()) {
        return Err("a tube needs a positive finite radius".into());
    }
    if pieces.is_empty() {
        return Err("a tube needs at least one piece".into());
    }
    let mut scale = radius;
    for piece in pieces {
        match piece {
            TubePiece::Line { a, b } => {
                scale = scale.max(len3(*a)).max(len3(*b));
                if !(len3(sub3(*b, *a)) > 0.0) {
                    return Err("a tube line piece has zero length".into());
                }
            }
            TubePiece::Arc {
                center,
                normal,
                x0,
                rho,
                angle,
            } => {
                scale = scale.max(len3(*center) + rho);
                if (len3(*normal) - 1.0).abs() > 1.0e-9
                    || (len3(*x0) - 1.0).abs() > 1.0e-9
                    || dot3(*normal, *x0).abs() > 1.0e-9
                {
                    return Err("a tube arc piece needs unit orthogonal axes".into());
                }
                if !(*rho > radius) || !rho.is_finite() {
                    return Err("a tube arc bends tighter than its section".into());
                }
                if !(*angle > 0.0 && *angle < std::f64::consts::TAU) {
                    return Err("a tube arc turns by a non-positive or full angle".into());
                }
            }
        }
    }
    let tol = 1.0e-7 * scale.max(1.0);
    let ends: Vec<_> = pieces
        .iter()
        .map(piece_ends)
        .collect::<Option<Vec<_>>>()
        .ok_or("a tube piece is degenerate")?;
    for pair in ends.windows(2) {
        let (_, _, end, t_end) = pair[0];
        let (start, t_start, _, _) = pair[1];
        if len3(sub3(end, start)) > tol || dot3(t_end, t_start) < 1.0 - 1.0e-9 {
            return Err("tube pieces do not join with a common tangent".into());
        }
    }
    let (o, t, _, _) = ends[0];
    let (x_dir, y_dir) = axes;
    let ax = unit3(x_dir).ok_or("the tube reference direction is zero")?;
    let ay = match y_dir {
        None => {
            if dot3(x_dir, t).abs() > 1.0e-9 {
                return Err(
                    "the tube reference direction is not normal to the start tangent".into(),
                );
            }
            cross3(t, ax)
        }
        Some(y) => {
            let ay = unit3(y).ok_or("the tube second direction is zero")?;
            if dot3(ax, ay).abs() > 1.0e-9 {
                return Err("the tube section directions are not orthogonal".into());
            }
            ay
        }
    };
    // A section plane at more than 60 degrees to the normal plane sweeps a
    // sliver; outside the construction.
    if dot3(cross3(ax, ay), t).abs() < 0.5 {
        return Err("the tube section is tilted more than 60 degrees off the path".into());
    }
    Ok(TubeFrame { o, t, ax, ay })
}

/// The section's in-plane directions at the chain start (`None` second
/// direction: the plane normal to the start tangent).
pub(crate) type TubeAxes = ([f64; 3], Option<[f64; 3]>);

/// The arc chunks of one arc piece: equal turns of at most a quarter turn.
pub(crate) fn tube_arc_chunks(angle: f64) -> usize {
    ((angle / std::f64::consts::FRAC_PI_2) - 1.0e-9)
        .ceil()
        .max(1.0) as usize
}

/// The stations of one arc chunk: equal turns of at most pi/16.
pub(crate) fn tube_chunk_steps(chunk: f64) -> usize {
    ((chunk / (std::f64::consts::PI / 16.0)) - 1.0e-9)
        .ceil()
        .max(1.0) as usize
}

/// The section frames at the realized stations, in chain order: both ends of
/// every line piece and every pi/16 turn of every arc piece (shared joints
/// listed once).
pub(crate) fn tube_station_frames(
    radius: f64,
    axes: TubeAxes,
    pieces: &[TubePiece],
) -> Result<Vec<TubeFrame>, String> {
    let mut frame = tube_start_frame(radius, axes, pieces)?;
    let mut out = vec![frame];
    for piece in pieces {
        match piece {
            TubePiece::Line { a, b } => {
                frame.o = add3(frame.o, sub3(*b, *a));
                out.push(frame);
            }
            TubePiece::Arc {
                center,
                normal,
                angle,
                ..
            } => {
                let chunks = tube_arc_chunks(*angle);
                let chunk = angle / chunks as f64;
                let steps = tube_chunk_steps(chunk);
                let start = frame;
                for k in 1..=chunks * steps {
                    let turned =
                        start.turned(*center, *normal, angle * k as f64 / (chunks * steps) as f64);
                    out.push(turned);
                }
                frame = start.turned(*center, *normal, *angle);
            }
        }
    }
    Ok(out)
}

/// The exact volume (rigid-motion flux of the section disk).
pub(crate) fn tube_volume(
    radius: f64,
    axes: TubeAxes,
    pieces: &[TubePiece],
) -> Result<f64, Refusal> {
    let mut frame = tube_start_frame(radius, axes, pieces).map_err(|_| Refusal::Empty)?;
    // Rigid-motion flux of the section disk (area A, centre o, unit normal
    // n): a translation by L along t sweeps A L |n . t|; a turn by angle
    // about an axis through c along k sweeps A angle |k . ((o - c) x n)|.
    let area = std::f64::consts::PI * radius * radius;
    let mut v = 0.0;
    for piece in pieces {
        let n = cross3(frame.ax, frame.ay);
        match piece {
            TubePiece::Line { a, b } => {
                let d = sub3(*b, *a);
                v += area * dot3(n, d).abs();
                frame.o = add3(frame.o, d);
            }
            TubePiece::Arc {
                center,
                normal,
                angle,
                ..
            } => {
                v += area * angle * dot3(*normal, cross3(sub3(frame.o, *center), n)).abs();
                frame = frame.turned(*center, *normal, *angle);
            }
        }
    }
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(Refusal::Empty)
    }
}

/// The axis-aligned box: the exact disk extent `radius sqrt(1 - t_k^2)` at
/// every station, widened by the largest centreline sagitta between arc
/// stations (so the box encloses the tube).
pub(crate) fn tube_bbox(
    radius: f64,
    axes: TubeAxes,
    pieces: &[TubePiece],
) -> Result<[[f64; 3]; 2], Refusal> {
    let frames = tube_station_frames(radius, axes, pieces).map_err(|_| Refusal::Empty)?;
    let sag = pieces
        .iter()
        .map(|piece| match piece {
            TubePiece::Line { .. } => 0.0,
            TubePiece::Arc { rho, angle, .. } => {
                let chunks = tube_arc_chunks(*angle);
                let step = angle / (chunks * tube_chunk_steps(angle / chunks as f64)) as f64;
                // Centreline sagitta plus the disk's own tilt between stations.
                rho * (1.0 - (0.5 * step).cos()) + radius * (0.5 * step).sin()
            }
        })
        .fold(0.0_f64, f64::max);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for f in &frames {
        for k in 0..3 {
            let n = cross3(f.ax, f.ay);
            let e = radius * (1.0 - n[k] * n[k]).max(0.0).sqrt() + sag;
            min[k] = min[k].min(f.o[k] - e);
            max[k] = max[k].max(f.o[k] + e);
        }
    }
    if min.iter().chain(max.iter()).all(|c| c.is_finite()) {
        Ok([min, max])
    } else {
        Err(Refusal::Empty)
    }
}

/// The section angular steps of the render mesh and the realized rings.
pub(crate) const TUBE_RING: usize = 32;

/// The render triangles: rings of `TUBE_RING` section points at every
/// station, quads between consecutive rings, fans at both caps.
pub(crate) fn tube_mesh(
    radius: f64,
    axes: TubeAxes,
    pieces: &[TubePiece],
) -> Result<Vec<[f64; 9]>, Refusal> {
    let frames = tube_station_frames(radius, axes, pieces).map_err(|_| Refusal::Empty)?;
    let n = TUBE_RING;
    let rings: Vec<Vec<[f64; 3]>> = frames
        .iter()
        .map(|f| {
            (0..n)
                .map(|i| f.point(radius, std::f64::consts::TAU * i as f64 / n as f64))
                .collect()
        })
        .collect();
    let tri = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| -> [f64; 9] {
        [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
    };
    let mut out = Vec::new();
    for w in rings.windows(2) {
        let (r0, r1) = (&w[0], &w[1]);
        for i in 0..n {
            let j = (i + 1) % n;
            out.push(tri(r0[i], r0[j], r1[j]));
            out.push(tri(r0[i], r1[j], r1[i]));
        }
    }
    let (first, last) = (&frames[0], &frames[frames.len() - 1]);
    let (r0, rn) = (&rings[0], &rings[rings.len() - 1]);
    for i in 0..n {
        let j = (i + 1) % n;
        out.push(tri(first.o, r0[j], r0[i]));
        out.push(tri(last.o, rn[i], rn[j]));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }

    #[test]
    fn a_quarter_bend_between_two_lines_has_the_pappus_volume() {
        let pieces = vec![
            TubePiece::Line {
                a: [0.0, -5.0, 0.0],
                b: [0.0, 0.0, 0.0],
            },
            TubePiece::Arc {
                center: [3.0, 0.0, 0.0],
                normal: [0.0, 0.0, -1.0],
                x0: [-1.0, 0.0, 0.0],
                rho: 3.0,
                angle: std::f64::consts::FRAC_PI_2,
            },
            TubePiece::Line {
                a: [3.0, 3.0, 0.0],
                b: [8.0, 3.0, 0.0],
            },
        ];
        let v = tube_volume(1.0, ([0.0, 0.0, 1.0], None), &pieces).must("volume");
        let exact = std::f64::consts::PI * (10.0 + 1.5 * std::f64::consts::PI);
        assert!((v - exact).abs() < 1.0e-12 * exact);
        let frames = tube_station_frames(1.0, ([0.0, 0.0, 1.0], None), &pieces).must("frames");
        let last = frames[frames.len() - 1];
        assert!((last.o[0] - 8.0).abs() < 1.0e-12 && (last.o[1] - 3.0).abs() < 1.0e-12);
        assert!((last.t[0] - 1.0).abs() < 1.0e-12);
        assert!(
            !tube_mesh(1.0, ([0.0, 0.0, 1.0], None), &pieces)
                .must("mesh")
                .is_empty()
        );
    }

    #[test]
    fn a_tilted_section_sweeps_its_flux_volume() {
        // Section circle tilted by a about y off the x-directed path: a line
        // of length L sweeps A L cos(a); an arc about z (centreline radius R)
        // sweeps A angle R cos(a), the disk normal keeping its tilt.
        let a = 0.3_f64;
        let (s, c) = a.sin_cos();
        let axes = ([0.0, 1.0, 0.0], Some([s, 0.0, -c]));
        let area = std::f64::consts::PI;
        let line = vec![TubePiece::Line {
            a: [0.0, 0.0, 0.0],
            b: [10.0, 0.0, 0.0],
        }];
        let v = tube_volume(1.0, axes, &line).must("line volume");
        assert!((v - area * 10.0 * c).abs() < 1.0e-12 * v, "{v}");
        let arc = vec![TubePiece::Arc {
            center: [0.0, 5.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x0: [0.0, -1.0, 0.0],
            rho: 5.0,
            angle: 1.0,
        }];
        let v = tube_volume(1.0, axes, &arc).must("arc volume");
        assert!((v - area * 5.0 * c).abs() < 1.0e-12 * v, "{v}");
        assert!(
            tube_start_frame(
                1.0,
                ([0.0, 1.0, 0.0], Some([0.9, 0.0, -0.1f64.sqrt()])),
                &line
            )
            .is_err()
        );
    }

    #[test]
    fn a_kinked_chain_and_a_tight_bend_refuse() {
        let kinked = vec![
            TubePiece::Line {
                a: [0.0, 0.0, 0.0],
                b: [1.0, 0.0, 0.0],
            },
            TubePiece::Line {
                a: [1.0, 0.0, 0.0],
                b: [1.0, 1.0, 0.0],
            },
        ];
        assert!(tube_start_frame(0.1, ([0.0, 0.0, 1.0], None), &kinked).is_err());
        let tight = vec![TubePiece::Arc {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x0: [1.0, 0.0, 0.0],
            rho: 1.0,
            angle: 1.0,
        }];
        assert!(tube_start_frame(1.5, ([0.0, 0.0, 1.0], None), &tight).is_err());
    }
}
