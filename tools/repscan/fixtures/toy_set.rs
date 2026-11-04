// Toy second vocabulary for the profile-separation test.

pub enum Boundary {
    North,
    South,
}

pub struct GridState {
    pub boundary: GridSet<Boundary>,
}
