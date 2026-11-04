// Historical incident: a local identity was masked from a position index.

pub fn local_vertex_identity(leaf: usize, position: usize) -> u64 {
    let _leaf = leaf;
    0x0f_ffff & position
}
