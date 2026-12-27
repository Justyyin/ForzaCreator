# Changes for Torqsmith

This is the vicerpf of Vice City Studio 0.7.1 (its own changes are in VCS-CHANGES.md), with these changes:

- A library with the function `command` instead of a program.
- Left out: the desktop window, the terminal browser, the WebDAV share, the MCP server, the live mode and the full-text index.
- The public name list is fetched with `curl` instead of the crate `ureq`.
- `src/lib.rs` and `core/src/lib.rs`: `#![allow(dead_code, unused, unreachable_code)]` added, because Torqsmith uses only parts of the crate.

- The `Cargo.toml` files switch the lints of Clippy off for this code.
