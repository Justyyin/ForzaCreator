fn main() {
    println!("cargo:rerun-if-changed=src/bridge.cpp");
    println!("cargo:rerun-if-changed=vendor");
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").file("src/bridge.cpp").include("vendor/acl").include("vendor/rtm").opt_level(2).warnings(false);
    // The same numbers on every processor
    build.flag_if_supported("-ffp-contract=off");
    if std::env::var_os("CARGO_FEATURE_ENCODE").is_some() {
        build.define("FC_ENCODE", None);
    } else {
        // Reading needs nothing from the C++ library, so the program does not depend on one.
        build.flag_if_supported("-fno-exceptions").flag_if_supported("-fno-rtti").cpp_link_stdlib(None);
    }
    build.compile("forzacreator_acl");
}
