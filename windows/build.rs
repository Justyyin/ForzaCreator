//! Puts icon, version and manifest into the program. `torqsmith.res` is made by `resources.py`.

fn main() {
    println!("cargo:rerun-if-changed=torqsmith.res");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        println!("cargo:rustc-link-arg-bins={}/torqsmith.res", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    }
}
