//! Runs the Lua test suite (tests/test.lua) from within `cargo test`.
//!
//! This is what makes mutation testing meaningful for this crate: cargo-mutants
//! mutates src/lib.rs, rebuilds, and runs `cargo test` — which executes the
//! full Lua assertion suite against the mutated module, so surviving mutants
//! are real coverage gaps, not just "unreached code".
//!
//! The cdylib is loaded through the raw Lua C API (mlua's safe `Lua::new_with`
//! disables C-module loading, so `require` alone cannot work here); the module
//! table is pre-registered in `package.loaded` and the suite runs via
//! luaL_loadfile + lua_pcall.

use std::ffi::CStr;

use libloading::Library;
use mlua::ffi;

#[test]
fn lua_suite() {
    lua_image::fixtures::generate_fixtures("tests");

    // Locate the freshly built cdylib: cargo test builds it in target/<profile>.
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"));
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    let module_file = if cfg!(target_os = "windows") {
        "lua_image.dll"
    } else if cfg!(target_os = "macos") {
        "liblua_image.dylib"
    } else {
        "liblua_image.so"
    };
    let module_path = target_dir.join(profile).join(module_file);
    // cargo test builds the rlib that this test links, but NOT the cdylib in
    // a fresh tree (cargo test only produces the cdylib when its fingerprint
    // already exists). The suite must run against the current source, so
    // rebuild the module on demand — incrementally cheap in a serial
    // mutation run (the rlib is already compiled).
    let mut cmd = std::process::Command::new("cargo");
    if cfg!(target_os = "windows") {
        // the module must link the MinGW Lua; select the GNU toolchain via
        // RUSTUP_TOOLCHAIN (the cargo on PATH is the rustup shim)
        cmd.env("RUSTUP_TOOLCHAIN", "stable-x86_64-pc-windows-gnu");
    }
    // --profile test reuses the dependency cache from the cargo-mutants build
    // phase (a plain dev-profile build would recompile everything and make
    // mutation runs ~5x slower). The test profile still emits the cdylib
    // into target/debug.
    let output = cmd
        .arg("build")
        .arg("--profile")
        .arg("test")
        .arg("--quiet")
        .output()
        .expect("run cargo build for the cdylib");
    assert!(
        output.status.success(),
        "cargo build for the cdylib failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(module_path.exists(), "module not built: {}", module_path.display());

    unsafe {
        let state = ffi::luaL_newstate();
        assert!(!state.is_null(), "luaL_newstate failed");
        ffi::luaL_openlibs(state);

        // dlopen the module and call luaopen_lua_image; it leaves the module
        // table on the stack. Register it in package.loaded so the suite's
        // `require("lua_image")` hits it without a second dlopen.
        let lib = Library::new(&module_path).expect("dlopen lua_image module");
        let luaopen: libloading::Symbol<
            unsafe extern "C" fn(*mut ffi::lua_State) -> i32,
        > = lib.get(b"luaopen_lua_image").expect("luaopen_lua_image symbol");
        luaopen(state);
        ffi::lua_getglobal(state, c"package".as_ptr());
        ffi::lua_getfield(state, -1, c"loaded".as_ptr());
        ffi::lua_pushvalue(state, -3);
        ffi::lua_setfield(state, -2, c"lua_image".as_ptr());
        ffi::lua_settop(state, 0);

        // Run the suite.
        let script = c"tests/test.lua";
        if ffi::luaL_loadfile(state, script.as_ptr()) != 0 {
            panic!("cannot load tests/test.lua: {}", lua_error(state));
        }
        if ffi::lua_pcall(state, 0, 0, 0) != 0 {
            panic!("Lua test suite failed: {}", lua_error(state));
        }
        ffi::lua_close(state);
    }
}

unsafe fn lua_error(state: *mut ffi::lua_State) -> String {
    let msg = ffi::lua_tostring(state, -1);
    if msg.is_null() {
        "unknown error".to_string()
    } else {
        CStr::from_ptr(msg).to_string_lossy().into_owned()
    }
}
