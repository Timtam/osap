//! Delay-loads DirectML.dll, which the ONNX Runtime linked into this crate imports and never uses.
//!
//! `ort`'s download is a static `onnxruntime.lib` built with its DirectML execution provider, so
//! every executable that links it imports that DLL. An ordinary import is loaded before `main`,
//! and where the DLL is missing Windows does not start the application at all: `0xC0000135`, no
//! window, no speech and an empty log. The neural recogniser's session runs on the processor alone
//! (`backend/paddle_ocr.rs`) and never calls into DirectML. Delay-loaded, the DLL is opened at the
//! first call into it, which is never, so it is neither needed nor shipped. ONNX Runtime's own
//! Windows build delay-loads it as well.
//!
//! **Every executable that links this crate has to ask for it itself**: cargo hands a native
//! library on to a dependent, but not a link argument. The argument here covers `cargo test -p
//! host`; `crates/app/build.rs` has the same one for the application, and `crates/app/tests/
//! directml.rs` reads the linked executable and fails when it is lost. The library that does the
//! delayed loading, `delayimp`, is handed on, so it is named here alone.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // The target's, not this machine's: on a Mac ONNX Runtime is a dylib opened at run time.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-lib=dylib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:DirectML.dll");
    }
}
