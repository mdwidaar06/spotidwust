//! Fixed values instead of asking git, which would build this again for every
//! commit. They are what the published crate gets as well.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=VERGEN_GIT_SHA=VERGEN_IDEMPOTENT_OUTPUT");
    println!("cargo:rustc-env=VERGEN_GIT_COMMIT_DATE=VERGEN_IDEMPOTENT_OUTPUT");
    println!("cargo:rustc-env=VERGEN_BUILD_DATE=2025-11-10");
    println!("cargo:rustc-env=LIBRESPOT_BUILD_ID=spotidwd");
}
