//! The application starts, and its neural recogniser reads, on a computer without DirectML.dll.
//!
//! The ONNX Runtime linked in imports that DLL and the application never uses it (`crates/host/
//! build.rs`), so it is delay-loaded and is not in the package. Nothing else would notice a lost
//! `/DELAYLOAD`: this computer and most others have a DirectML.dll in System32, and the
//! application starts there either way. On one that has none, Windows ends it before `main`, with
//! no window, no speech and an empty log. So the finished executable is read here, not tried.
//!
//! A test file of its own, because it is a process of its own: the second test asks what this
//! process has loaded, and nothing else runs in it.
#![cfg(windows)]

use object::read::pe::PeFile64;
use object::LittleEndian as LE;

const DIRECTML: &str = "DirectML.dll";

/// The DLLs an executable names: those Windows loads before `main`, without which it does not
/// start, and those loaded at the first call into them.
struct Imports {
    at_start: Vec<String>,
    delayed: Vec<String>,
}

/// Reads the two import tables of the executable at `path`, without running it.
fn imports(path: &str) -> Imports {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let exe = PeFile64::parse(&*bytes).expect("a 64-bit Windows executable");
    let text = |name: &[u8]| String::from_utf8_lossy(name).into_owned();

    let mut at_start = Vec::new();
    let table = exe.import_table().expect("a readable import table").expect("an import table");
    let mut dlls = table.descriptors().expect("readable imports");
    while let Some(dll) = dlls.next().expect("a readable import") {
        at_start.push(text(table.name(dll.name.get(LE)).expect("the DLL's name")));
    }

    let mut delayed = Vec::new();
    if let Some(table) = exe.delay_load_import_table().expect("a readable delay-load table") {
        let mut dlls = table.descriptors().expect("readable delay-loaded imports");
        while let Some(dll) = dlls.next().expect("a readable delay-loaded import") {
            delayed.push(text(table.name(dll.dll_name_rva.get(LE)).expect("the DLL's name")));
        }
    }
    Imports { at_start, delayed }
}

/// Windows can start the application without DirectML.dll: the executable names it among the
/// delay-loaded DLLs alone. The executable cargo built for this test is the one `package.ps1`
/// ships when the profile is release, as in CI.
#[test]
fn the_application_starts_without_directml() {
    let found = imports(env!("CARGO_BIN_EXE_automation-platform"));
    println!("loaded before main: {}", found.at_start.join(", "));
    println!("loaded at the first call: {}", found.delayed.join(", "));
    let names = |dlls: &[String]| dlls.iter().any(|dll| dll.eq_ignore_ascii_case(DIRECTML));

    assert!(
        !names(&found.at_start),
        "the application needs {DIRECTML} to start, and the package has none: crates/app/build.rs no longer \
         delay-loads it"
    );
    // So that the check above cannot pass by finding nothing at all.
    assert!(
        names(&found.delayed),
        "nothing imports {DIRECTML} any more, so ONNX Runtime was built without it: take /DELAYLOAD:{DIRECTML} out of \
         crates/host/build.rs and crates/app/build.rs, and see what this ONNX Runtime imports in its place"
    );
}

/// The recogniser is made and reads a picture, and DirectML.dll is never opened for it. That the
/// file is missing would prove nothing here, since System32 has one, so the process is asked
/// whether it has loaded it.
#[test]
fn the_recogniser_reads_without_loading_directml() {
    // `ocr-bench --paddle-probe`: the session, one picture read by it and one line printed; no
    // window, no capture, no speech and no log.
    assert_eq!(host::ocr_bench(&["--paddle-probe".to_string()]), 0, "the recogniser did not read; its line says why");

    let name: Vec<u16> = DIRECTML.encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; the call takes no reference to the module.
    let loaded = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(name.as_ptr()) };
    assert!(loaded.is_null(), "{DIRECTML} was loaded to make the recogniser or to read with it, and the package has none");
}
