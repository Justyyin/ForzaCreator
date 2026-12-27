//! Torqsmith leaves out the full-text index of vicerpf (`search`). Without an index nothing is found in one, as in
//! the original before `search build` was run.

use anyhow::Result;
use std::path::Path;
use vicerpf_core::platform::Platform;

pub fn dictionaries(_: &Platform, _: Option<&Path>, _: &Path, hashes: &[u64]) -> Result<Vec<Vec<String>>> {
    Ok(vec![Vec::new(); hashes.len()])
}

pub fn mentions(_: Option<&Path>, _: u64) -> Vec<(String, String)> {
    Vec::new()
}

pub fn mentions_of(_: Option<&Path>, _: &Path, _: u64) -> Vec<(String, String)> {
    Vec::new()
}
