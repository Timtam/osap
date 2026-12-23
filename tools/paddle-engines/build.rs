//! Delay-loads DirectML.dll, which the ONNX Runtime linked in imports and this tool never uses, as
//! `crates/host/build.rs` does for the application and for the same reasons.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    // tract alone links no ONNX Runtime, so there would be nothing to delay.
    let ort = std::env::var_os("CARGO_FEATURE_ORT").is_some();
    if target_os == "windows" && target_env == "msvc" && ort {
        println!("cargo:rustc-link-lib=dylib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:DirectML.dll");
    }
}
