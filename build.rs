fn main() {
    // On macOS, a Lua module's Lua API symbols are resolved at load time
    // from the host process, so the cdylib must allow undefined symbols
    // (mlua docs: cargo rustc -- -C link-arg=-undefined -C link-arg=dynamic_lookup).
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rustc-cdylib-link-arg=-undefined");
        println!("cargo:rustc-cdylib-link-arg=dynamic_lookup");
    }
}
