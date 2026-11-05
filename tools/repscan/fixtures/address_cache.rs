// Historical FV-1 incident: an address key cached a borrowed cell across a
// mutation.

pub fn cache_key(cell: &u8) -> usize {
    std::ptr::addr_of!(*cell) as usize
}
