// Historical FV-1 incident: a coarse bracket was graded Certified although a
// tolerance comparison decided the grade.

pub enum P2Grade {
    Certified,
    Snapped,
    FloatDecided,
}

pub fn grade(distance: f64, tau: f64) -> P2Grade {
    if distance <= tau {
        P2Grade::Certified
    } else {
        P2Grade::FloatDecided
    }
}
