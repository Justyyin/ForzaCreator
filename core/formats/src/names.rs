//! Shader parameter names by hash.

pub fn lookup(hash: u32) -> Option<&'static str> {
    let table = crate::name_table::NAMES;
    table.binary_search_by_key(&hash, |e| e.0).ok().map(|i| table[i].1)
}

/// Hash of a known name, without regard to case.
pub fn find(name: &str) -> Option<u32> {
    crate::name_table::NAMES.iter().find(|e| e.1.eq_ignore_ascii_case(name)).map(|e| e.0)
}
