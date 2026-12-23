use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let lua_root = manifest_dir.join("../../third_party/lua-5.3.6/src");
    let shim = manifest_dir.join("../../third_party/lua_shim.c");

    println!("cargo:rerun-if-changed={}", shim.display());
    println!("cargo:rerun-if-changed={}", lua_root.display());

    let mut lua_files: Vec<PathBuf> = Vec::new();
    let entries = fs::read_dir(&lua_root).unwrap_or_else(|error| {
        panic!(
            "cannot read Lua source directory {}: {error}",
            lua_root.display()
        )
    });
    for entry in entries {
        let path = entry.expect("read Lua source entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("c") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        // The standalone interpreter and luac front end are not part of the library.
        if matches!(name, "lua.c" | "luac.c" | "onelua.c") {
            continue;
        }
        lua_files.push(path);
    }
    lua_files.sort();

    let mut build = cc::Build::new();
    build
        .include(&lua_root)
        .files(&lua_files)
        .file(&shim)
        .warnings(false)
        .opt_level(2);
    build.compile("xenora_lua");
}
