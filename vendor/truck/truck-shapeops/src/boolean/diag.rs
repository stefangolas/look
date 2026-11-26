//! Diagnostic switches read from the environment (debug output only; no
//! decision reads them).
//!
//! A face filter variable holds a comma list of `leaf:face`, `leaf:*` or
//! `*`, e.g. `LOOK_FACE_ARCS=0:56,2:6`. A limit variable holds a count.
//! Each variable is read once per process.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
enum Item {
    All,
    Leaf(usize),
    Face(usize, u32),
    Number(u64),
}

fn parse(value: &str) -> Vec<Item> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .filter_map(|item| {
            if item == "*" {
                return Some(Item::All);
            }
            if let Some((leaf, face)) = item.split_once(':') {
                let leaf = leaf.parse().ok()?;
                return Some(if face == "*" {
                    Item::Leaf(leaf)
                } else {
                    Item::Face(leaf, face.parse().ok()?)
                });
            }
            let number = match item.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16).ok()?,
                None => item.parse().ok()?,
            };
            Some(Item::Number(number))
        })
        .collect()
}

type Parsed = Option<std::sync::Arc<Vec<Item>>>;

thread_local! {
    /// This thread's copy of the process cache below, keyed by the name's
    /// address and length: a hot-loop query takes no lock.
    static LOCAL: std::cell::RefCell<std::collections::HashMap<(usize, usize), Parsed>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The parsed value of `var`, read from the environment once per process.
fn items(var: &'static str) -> Parsed {
    let key = (var.as_ptr() as usize, var.len());
    if let Some(found) = LOCAL.with(|local| local.borrow().get(&key).cloned()) {
        return found;
    }
    static CACHE: OnceLock<Mutex<BTreeMap<&'static str, Parsed>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    let found = {
        let mut cache = match cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        cache
            .entry(var)
            .or_insert_with(|| {
                std::env::var(var)
                    .ok()
                    .map(|value| std::sync::Arc::new(parse(&value)))
            })
            .clone()
    };
    LOCAL.with(|local| local.borrow_mut().insert(key, found.clone()));
    found
}

/// Whether the variable is set at all.
pub fn on(var: &'static str) -> bool {
    items(var).is_some()
}

/// Whether the face filter in `var` selects face `face` of leaf `leaf`.
pub fn face(var: &'static str, leaf: usize, face: u32) -> bool {
    items(var).is_some_and(|items| {
        items.iter().any(|item| match item {
            Item::All => true,
            Item::Leaf(wanted) => *wanted == leaf,
            Item::Face(wanted_leaf, wanted_face) => *wanted_leaf == leaf && *wanted_face == face,
            Item::Number(_) => false,
        })
    })
}

/// Whether the number list in `var` holds `number` (decimal or 0x hex).
pub fn number(var: &'static str, number: u64) -> bool {
    items(var).is_some_and(|items| {
        items
            .iter()
            .any(|item| matches!(item, Item::All) || *item == Item::Number(number))
    })
}

/// The count in `var`, or `default` when it is unset or not a number.
pub fn limit(var: &'static str, default: usize) -> usize {
    std::env::var(var)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_list_parses_faces_leaves_numbers_and_all() {
        assert_eq!(
            parse("0:56, 2:*,*,0x1f,7,bad,3:x"),
            vec![
                Item::Face(0, 56),
                Item::Leaf(2),
                Item::All,
                Item::Number(31),
                Item::Number(7)
            ]
        );
    }
}
