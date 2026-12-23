//! Compiles prism from `vendor/` and installs it into `OUT_DIR`.
//!
//! Everything unusual in here is a guard against a failure that is silent. Three of them
//! were found by building the library and running the result rather than by reading it:
//!
//!   * a wrong `CMAKE_MSVC_RUNTIME_LIBRARY` gives two C runtimes in one process, announced
//!     only by an `LNK4098` buried in cargo's output;
//!   * a missing `/EHsc` gives a library that catches its exceptions and leaves its locks held
//!     and its COM references counted, announced only by a `C4530` in the same output;
//!   * and a mistyped or upstream-renamed option is a *warning* in CMake and exit 0, so the
//!     backend you asked for is simply not built and nothing says so.
//!
//! Until prism 0.18.3 there was a fourth, the delay-load flags for the backends that call a
//! vendor's DLL. Prism loads those DLLs itself now, when a backend is opened, so nothing in
//! the executable names them and no crate that links prism has to say anything about them.
//!
//! So this script asserts its own outcome afterwards instead of trusting that the arguments
//! it passed had the effect it wanted.

use std::path::{Path, PathBuf};

/// What gets compiled in, and what deliberately does not.
///
/// `uia` is off because it "speaks" by raising a UI Automation notification: it initialises
/// on any window this process owns, returns success, and makes no sound when nothing is
/// listening. A success code for silence is the one thing this application cannot have.
///
/// `system_access` and `window_eyes` are off because they are the only two backends prism
/// marks `LEGACY`, and dropping them lets the legacy path go with them. Losing System Access
/// is a real regression — `package.ps1` ships `SAAPI64.dll` today precisely for it.
///
/// `clipboard` and `no_speech` are off because they are not speech: one puts the line on the
/// user's clipboard, over whatever was there, and the other reports success and does nothing.
/// The GDK speech engine is not named here because CMake has no such option until it has
/// found a Microsoft GDK; `PRISM_BACKEND_DEFAULT` below keeps it out where there is one.
///
/// `dolphin` is off for now, and wants a step of its own. It refuses any line longer than 2033
/// UTF-16 units with an error the speech layer reads as a lost screen reader, so long lines
/// have to be cut or split first; and `docs/api/speech.md` promises modules exactly nine
/// engines.
///
/// The four readers nobody here can test — `zdsr`, `pc_talker`, `boy_pc_reader`,
/// `sense_reader` — are on. Not being able to test them is not a reason to withhold them
/// from the people who use them, and each refuses to open while its reader is not running.
const BACKENDS: &[(&str, bool)] = &[
    ("nvda", true),
    ("jaws", true),
    ("zoom_text", true),
    ("sapi", true),
    ("onecore", true),
    ("zdsr", true),
    ("pc_talker", true),
    ("boy_pc_reader", true),
    ("sense_reader", true),
    ("uia", false),
    ("system_access", false),
    ("window_eyes", false),
    ("dolphin", false),
    ("clipboard", false),
    ("no_speech", false),
];

fn main() {
    // Emitting any rerun line at all stops cargo defaulting to "re-run if anything in the
    // package changed", which is what keeps a no-op build instant despite `vendor/`.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        // Before anything reads `vendor/`, which on a Mac runner is an empty directory.
        return;
    }
    if !cfg!(windows) {
        panic!(
            "prism-sys targets Windows but is being built from a {} host. There is no \
             cross-compilation path: prism needs MSVC, the Windows SDK and midl.exe.",
            std::env::consts::OS
        );
    }

    #[cfg(windows)]
    windows::build();
}

#[cfg(windows)]
mod windows {
    use super::*;

    pub fn build() {
        let vendor = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("vendor");
        if !vendor.join("CMakeLists.txt").is_file() {
            panic!(
                "crates/prism-sys/vendor is empty. It is a git submodule:\n\n    \
                 git submodule update --init crates/prism-sys/vendor\n"
            );
        }

        let midl = find_midl();
        let mut cfg = cmake::Config::new(&vendor);
        let mut defined: Vec<(String, String)> = Vec::new();
        let mut define = |cfg: &mut cmake::Config, key: &str, value: &str| {
            cfg.define(key, value);
            defined.push((key.to_string(), value.to_string()));
        };

        // Release regardless of cargo's profile. prism is a third-party library nobody here
        // steps through, a debug build of it is far slower to compile and to run, and its
        // own default runtime-library setting is a generator expression that resolves to the
        // *static debug* CRT under Debug — which is the two-CRT trap, with mismatched
        // iterator debug levels on top.
        cfg.profile("Release");

        // Explicitly, and not through the `cmake` crate's `static_crt` helper: that one sets
        // a bare compiler flag which CMake's own setting then overrides. Prism has no option
        // of this name to check it against, so `assert_dynamic_crt` reads the result instead.
        cfg.define("CMAKE_MSVC_RUNTIME_LIBRARY", "MultiThreadedDLL");
        // The `cmake` crate hands CMake a complete CMAKE_CXX_FLAGS, which replaces the default
        // one, and with it CMake's own `/EHsc`. Without that flag MSVC still runs a `catch` but
        // skips the destructors on the way to it, so an exception prism handles leaves its
        // locks held and its COM references counted. Prism relies on exceptions throughout,
        // and the compiler says so only as C4530 in output cargo hides. Until 2026-12-23 the
        // library was built without it. `assert_unwinding` reads the result.
        cfg.cxxflag("/EHsc");
        // Upstream builds a DLL unless told otherwise, which would be a prism.dll to ship
        // beside the executable. The whole point here is that there is nothing to ship.
        define(&mut cfg, "PRISM_BUILD_SHARED", "OFF");

        // prism's own CMake requires MIDL unconditionally on Windows and, under the Ninja
        // generator, never finds it — its search keys off a variable only the Visual Studio
        // generator defines, so it works solely because a developer shell put the SDK on
        // PATH. Pre-seeding the `find_program` cache variable turns somebody else's
        // FATAL_ERROR into the message above.
        define(&mut cfg, "PRISM_MIDL_COMPILER", &midl.to_string_lossy());

        // Off unless named: upstream's default is AUTO, which compiles in every backend the
        // machine can build, so a new one would arrive with the next submodule bump and one
        // that needs an SDK would depend on whose machine it was.
        define(&mut cfg, "PRISM_BACKEND_DEFAULT", "OFF");
        for (name, on) in BACKENDS {
            let key = format!("PRISM_ENABLE_{}_BACKEND", name.to_uppercase());
            define(&mut cfg, &key, if *on { "ON" } else { "OFF" });
        }

        // Everything that is not a backend and not the library itself.
        for key in [
            "PRISM_ENABLE_TESTS",     // also the only place CPM is included, so this keeps
            "PRISM_ENABLE_DEMOS",     // the configure step offline
            "PRISM_ENABLE_GDEXTENSION",
            "PRISM_ENABLE_SHIMS",
            "PRISM_ENABLE_LINTING",
            "PRISM_ENABLE_LEGACY_BACKENDS",
        ] {
            define(&mut cfg, key, "OFF");
        }

        if let Some(ninja) = which("ninja.exe") {
            // Measured at 26 s for the full library. Not forced: a machine without ninja
            // should fall back to whatever generator CMake picks rather than fail.
            let _ = ninja;
            cfg.generator("Ninja");
        }

        // CMake reconfigures in place quite happily, and leaves the targets it no longer
        // builds behind as directories. That turns the check below into a reading of
        // everything ever built here rather than of what this configuration produced — which
        // is both a false alarm when the list shrinks and, worse, a place for a backend that
        // silently dropped out to hide. So a changed configuration starts from nothing.
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        discard_stale_build(&out, &defined);

        let dst = cfg.build();
        let build_dir = dst.join("build");

        assert_options_were_understood(&build_dir, &defined);
        assert_backends_built(&build_dir);
        let lib = dst.join("lib").join("prism.lib");
        assert_dynamic_crt(&lib);
        assert_unwinding(&lib);

        let header = dst.join("include").join("prism.h");
        assert!(
            header.is_file(),
            "prism installed without its header: {}",
            header.display()
        );

        generate_bindings(&dst);
        emit_link_directives(&dst);

        accept_build(&out);
    }

    /// Declares prism's C API from the header that was just compiled.
    ///
    /// Allowlisted, because `prism.h` includes `<windows.h>` on `_WIN32` and would otherwise
    /// bring the whole Win32 API along. `PRISM_STATIC` matters: without it every declaration
    /// comes back marked `__declspec(dllimport)`, which is the opposite of how this is linked.
    fn generate_bindings(dst: &Path) {
        ensure_libclang();
        let header = dst.join("include").join("prism.h");
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("prism.rs");

        bindgen::Builder::default()
            .header(header.to_string_lossy())
            // `prism.h` includes the generated `<prism_version.h>` with angle brackets, so
            // its own directory has to be on the search path even though it is right there.
            .clang_arg(format!("-I{}", dst.join("include").display()))
            .clang_arg("-DPRISM_STATIC")
            .allowlist_function("prism_.*")
            .allowlist_type("Prism.*")
            .allowlist_var("PRISM_.*")
            .derive_default(true)
            .layout_tests(true)
            .generate()
            .expect("bindgen could not read prism.h")
            .write_to_file(&out)
            .expect("cannot write the generated bindings");
    }

    /// Points bindgen at Visual Studio's own LLVM if the shell did not.
    ///
    /// `run-dev.ps1` and `package.ps1` already do exactly this for wxdragon, so a build from
    /// a plain shell works there and would otherwise stop here. There is deliberately no
    /// fallback to a checked-in bindings file: a missing libclang must be a loud failure,
    /// because the quiet alternative is declarations that no longer match the library.
    fn ensure_libclang() {
        println!("cargo:rerun-if-env-changed=LIBCLANG_PATH");
        if std::env::var_os("LIBCLANG_PATH").is_some() {
            return;
        }
        let Some(root) = std::env::var_os("ProgramFiles") else {
            return;
        };
        let vs = Path::new(&root).join("Microsoft Visual Studio");
        // <year>/<edition>/VC/Tools/Llvm/x64/bin, e.g. 18/Community.
        let Ok(years) = std::fs::read_dir(&vs) else {
            return;
        };
        let mut found = Vec::new();
        for year in years.filter_map(|e| e.ok()) {
            let Ok(editions) = std::fs::read_dir(year.path()) else {
                continue;
            };
            for edition in editions.filter_map(|e| e.ok()) {
                let bin = edition
                    .path()
                    .join("VC")
                    .join("Tools")
                    .join("Llvm")
                    .join("x64")
                    .join("bin");
                if bin.join("libclang.dll").is_file() {
                    found.push(bin);
                }
            }
        }
        found.sort();
        if let Some(bin) = found.pop() {
            std::env::set_var("LIBCLANG_PATH", bin);
        }
    }

    /// What the final executable has to link, and how.
    fn emit_link_directives(dst: &Path) {
        println!("cargo:rustc-link-search=native={}", dst.join("lib").display());

        // A plain static link. Backends register themselves from static initialisers in object
        // files nothing refers to, which an ordinary link drops: up to 0.18.2 that gave an
        // application that linked, ran, exited 0 and offered ZERO backends, and this line said
        // `+whole-archive`. Since 0.18.3 prism's own object names every backend it was built with
        // (`/include:` directives, `cmake/PrismBackends.cmake`), so the linker keeps them. The
        // smoke test that asserts the backend NAMES is what holds upstream to that.
        println!("cargo:rustc-link-lib=static=prism");

        // Declared by prism only as CMake link dependencies, which a cargo link never sees.
        // Everything else prism needs is already claimed by directives inside the object
        // files themselves.
        for lib in ["rpcrt4", "onecore", "PowrProf"] {
            println!("cargo:rustc-link-lib=dylib={lib}");
        }
    }

    /// Wipes the build and install trees when the option set differs from last time.
    ///
    /// One full rebuild costs about half a minute. Reasoning about which leftovers are still
    /// true costs more than that the first time it is wrong.
    fn discard_stale_build(out: &Path, defined: &[(String, String)]) {
        let mut lines: Vec<String> = defined.iter().map(|(k, v)| format!("{k}={v}")).collect();
        lines.sort();
        let fingerprint = lines.join("
");
        let stamp = out.join("prism-config.fingerprint");

        if std::fs::read_to_string(&stamp).ok().as_deref() == Some(fingerprint.as_str()) {
            return;
        }
        for dir in ["build", "lib", "include", "share"] {
            let _ = std::fs::remove_dir_all(out.join(dir));
        }
        // Written only after the build succeeds, so an interrupted one starts clean again.
        std::fs::write(out.join("prism-config.fingerprint.pending"), &fingerprint)
            .expect("cannot write the configuration fingerprint");
        let _ = std::fs::remove_file(&stamp);
    }

    /// Records the configuration that produced the tree now on disk.
    fn accept_build(out: &Path) {
        let pending = out.join("prism-config.fingerprint.pending");
        if pending.is_file() {
            std::fs::rename(&pending, out.join("prism-config.fingerprint"))
                .expect("cannot record the configuration fingerprint");
        }
    }

    /// Fails if CMake ignored any option this script passed.
    ///
    /// An unknown `-D` is a warning CMake prints and then exits 0 on, leaving the variable in
    /// the cache with the type `UNINITIALIZED`. Upstream renames these: configuring v0.18.2
    /// with two option names that were real at v0.17.0 succeeded and silently built a
    /// different library. So every name is checked for a *typed* cache entry.
    fn assert_options_were_understood(build_dir: &Path, defined: &[(String, String)]) {
        let cache_path = build_dir.join("CMakeCache.txt");
        let cache = std::fs::read_to_string(&cache_path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", cache_path.display()));

        let mut ignored = Vec::new();
        for (key, _) in defined {
            // Entries look like `NAME:BOOL=ON`; an ignored one is `NAME:UNINITIALIZED=ON`.
            let typed = cache.lines().find_map(|l| {
                l.strip_prefix(key.as_str())
                    .and_then(|rest| rest.strip_prefix(':'))
                    .and_then(|rest| rest.split('=').next())
            });
            match typed {
                Some("UNINITIALIZED") | None => ignored.push(key.clone()),
                Some(_) => {}
            }
        }
        assert!(
            ignored.is_empty(),
            "prism ignored {} option(s) this build script set, so the library built is not \
             the one it asked for: {}.\nThe upstream option names have probably changed — \
             re-derive them from vendor/cmake/ and update BACKENDS or the list beside it.",
            ignored.len(),
            ignored.join(", ")
        );
    }

    /// Fails unless exactly the wanted backends were built.
    ///
    /// A backend can also drop out without any option being wrong: prism skips one whose
    /// platform or architecture does not match, and says so only in a summary line. This
    /// reads what was actually generated.
    fn assert_backends_built(build_dir: &Path) {
        let dir = build_dir.join("CMakeFiles");
        let mut built: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_prefix("prism_backend_")
                    .and_then(|n| n.strip_suffix(".dir"))
                    .map(|n| n.to_string())
            })
            .collect();
        built.sort();

        let mut wanted: Vec<String> = BACKENDS
            .iter()
            .filter(|(_, on)| *on)
            .map(|(n, _)| n.to_string())
            .collect();
        wanted.sort();

        assert_eq!(
            built,
            wanted,
            "prism built a different set of backends than this script asked for.\n  built:  \
             {}\n  wanted: {}",
            built.join(", "),
            wanted.join(", ")
        );
    }

    /// Fails if prism was compiled against the static C runtime.
    ///
    /// rustc's MSVC target always links the dynamic CRT, and two runtimes in one process
    /// means two heaps: an allocation made on one side and freed on the other corrupts the
    /// process, usually much later and somewhere unrelated. The linker says `LNK4098` and
    /// carries on, so this is asserted instead of hoped for.
    ///
    /// The archive carries its linker directives as plain text, which is why this needs no
    /// dumpbin and no extra dependency. They are quoted — `/DEFAULTLIB:"MSVCRT"` — and the
    /// quotes are what tells `MSVCRT` apart from the debug `MSVCRTD`, so they are matched
    /// rather than skipped over.
    fn assert_dynamic_crt(lib: &Path) {
        let bytes = std::fs::read(lib)
            .unwrap_or_else(|e| panic!("prism.lib missing at {}: {e}", lib.display()));
        let claims = |name: &str| {
            let needle = format!("DEFAULTLIB:\"{name}\"");
            bytes
                .windows(needle.len())
                .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
        };
        for runtime in ["LIBCMT", "LIBCMTD"] {
            assert!(
                !claims(runtime),
                "prism was built against the STATIC C runtime ({runtime}); rustc links the \
                 dynamic one. Two CRTs in one process is two heaps: memory allocated on one \
                 side and freed on the other corrupts the process, later and somewhere else. \
                 Check CMAKE_MSVC_RUNTIME_LIBRARY."
            );
        }
        assert!(
            claims("MSVCRT"),
            "prism.lib claims no dynamic C runtime at all, so it was built in a way this \
             script does not understand. Compare `dumpbin -directives` against what \
             CMAKE_MSVC_RUNTIME_LIBRARY was set to."
        );
    }

    /// Fails if prism was compiled without exception unwinding, that is, without `/EHsc`.
    ///
    /// The backends lock a mutex and then call into WinRT, which reports a vanished audio device
    /// by throwing. Without unwinding, the `catch` further out runs and the destructor that would
    /// have released the lock does not: the next line waits for that lock for good, and the plain
    /// voice is silent until a restart. The build says so in a warning nobody sees and succeeds.
    ///
    /// Read from the archive, like the C runtime above. With unwinding the compiler emits a
    /// small function for each destructor an exception has to run, and names it `?dtor$<n>@…`;
    /// the names stand in the objects' string tables as plain text. Without it there is not one
    /// of them: 0 in every library built before the flag, 909 in 0.18.2 and 1338 in 1.0.0-rc1
    /// with it.
    fn assert_unwinding(lib: &Path) {
        let bytes = std::fs::read(lib)
            .unwrap_or_else(|e| panic!("prism.lib missing at {}: {e}", lib.display()));
        let needle = b"?dtor$";
        assert!(
            bytes.windows(needle.len()).any(|w| w == needle),
            "prism was compiled without exception unwinding, so an exception it catches leaves \
             its locks held, and the plain voice can fall silent for good when an audio device \
             disappears. /EHsc has to reach the compiler: the `cmake` crate replaces \
             CMAKE_CXX_FLAGS, so it must be passed with `cxxflag`. (If prism is ever built with \
             link-time code generation, the names this looks for are not in the archive, and the \
             check needs another way to see.)"
        );
    }

    /// `midl.exe`, from PATH if a developer shell provided one, otherwise from the newest
    /// Windows SDK on disk.
    fn find_midl() -> PathBuf {
        if let Some(p) = which("midl.exe") {
            return p;
        }
        // The SDK lays its tools out as bin/<10.0.x.y>/<arch>/midl.exe. There is a
        // registry key for the root, but reading it would cost a dependency for something
        // that has been in the same two places for a decade.
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        let roots = [
            std::env::var("ProgramFiles(x86)").ok(),
            std::env::var("ProgramFiles").ok(),
        ];
        let mut candidates: Vec<PathBuf> = Vec::new();
        for root in roots.into_iter().flatten() {
            let bin = Path::new(&root).join("Windows Kits").join("10").join("bin");
            let Ok(entries) = std::fs::read_dir(&bin) else {
                continue;
            };
            for e in entries.filter_map(|e| e.ok()) {
                let midl = e.path().join(arch).join("midl.exe");
                if midl.is_file() {
                    candidates.push(midl);
                }
            }
        }
        // Directory names sort as versions well enough here: 10.0.22621.0 < 10.0.26100.0.
        candidates.sort();
        candidates.pop().unwrap_or_else(|| {
            panic!(
                "midl.exe not found. prism generates NVDA's RPC client from an IDL file, so \
                 the Windows SDK is required, as is the Visual Studio 'C++ ATL' component \
                 (prism.lib asks the linker for atls.lib). Both come from the Visual Studio \
                 installer."
            )
        })
    }

    /// The first `name` on PATH.
    fn which(name: &str) -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join(name))
                .find(|p| p.is_file())
        })
    }
}
