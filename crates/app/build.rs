//! Embeds the Windows application manifest into the executable, and delay-loads DirectML.dll.
//!
//! wxWidgets requires the app to declare a dependency on Common Controls v6 (otherwise it
//! warns at startup and falls back to legacy, less accessible controls).
//!
//! DirectML.dll is imported by the ONNX Runtime linked into `host` and never used. Without the
//! argument here the application would not start on a computer that has no copy of it.
//! `crates/host/build.rs` says why, and why each package that links an executable has to ask for
//! this itself; `tests/directml.rs` reads the finished executable and fails when it is lost.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let manifest_path = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("windows")
            .join("automation-platform.exe.manifest");
        println!("cargo:rerun-if-changed={}", manifest_path.display());
        println!("cargo:rustc-link-arg-bin=automation-platform=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=automation-platform=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
        // For this package's test executable too, which links `host` as the application does.
        println!("cargo:rustc-link-arg=/DELAYLOAD:DirectML.dll");
        // The unit-test build of main.rs has no `main` that would bring the import in, and the
        // linker warns (LNK4199) that there is nothing to delay in it. Were there nothing in the
        // application itself, tests/directml.rs would say so.
        println!("cargo:rustc-link-arg=/IGNORE:4199");
    }
}
