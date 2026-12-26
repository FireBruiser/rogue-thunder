fn main() {
    println!("cargo:rerun-if-changed=csrc/acl_wt.cpp");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .file("csrc/acl_wt.cpp")
        .include("csrc/acl/includes")
        .include("csrc/acl/external/rtm/includes")
        .warnings(false);
    if cfg!(target_env = "msvc") {
        build.flag("/std:c++17").flag("/EHsc");
    } else {
        build.flag("-std=c++17");
    }
    build.compile("wt_acl");
}
