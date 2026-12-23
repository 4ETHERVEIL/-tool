# Third-party notices — Xenora Tool 1.1.4

Xenora Tool bundles a native engine (`libxenora_engine.so`) built from
`apk/engine/` plus open-source components. The original license texts are kept
next to the code they cover.

## Native engine

| Component | Location | License | Notes |
| --- | --- | --- | --- |
| YARGI ENGINE (`yargi-core`, `yargi-lua`) | `apk/engine/crates/yargi-core`, `apk/engine/crates/yargi-lua`, `apk/engine/LICENSE-yargi-Apache-2.0.txt`, `apk/engine/NOTICE-yargi.txt` | Apache-2.0 | Tencent/Yargi PAK reader, extractor, repacker and PUBG Lua 5.3 bytecode tooling. Local patches add a callback progress hook (`Progress::with_hook` in `pak.rs`) and set the progress total in `repack.rs` so the Android front end receives real progress events. |
| unluac-rs | `apk/engine/vendor/unluac`, `apk/engine/LICENSE-unluac-MIT.txt` | MIT | Lua 5.3 decompiler used in-process by `yargi-lua`. |
| Lua 5.3.6 | `apk/engine/third_party/lua-5.3.6` | MIT | Copyright © 1994–2020 Lua.org, PUC-Rio. Compiled unmodified as a static library by `apk/engine/crates/xenora-apk/engine/build.rs`; the standalone `lua`/`luac` programs are not built. |
| `lua_shim.c` | `apk/engine/third_party/lua_shim.c` | MIT (part of Xenora Tool) | Small C wrapper around `luaL_loadbufferx` + `lua_dump`. |
| Rust crates | listed in `apk/engine/Cargo.lock` | per crate | `rayon`, `serde`, `serde_json`, `walkdir`, `cc`, `aes`, `flate2` (zlib-rs), `zstd`, `sha1`, `crc32fast`, `memmap2`, `chrono`, `thiserror`, `unluac` and their transitive dependencies. Each crate keeps its own license in the cargo registry; `zstd` is BSD-3-Clause/MIT. |

## Android app

| Component | License |
| --- | --- |
| Kotlin, kotlinx.coroutines | Apache-2.0 |
| AndroidX (Core, Activity, Lifecycle, Compose UI, Foundation, Material 3) | Apache-2.0 |
| Material Icons Extended (`androidx.compose.material:material-icons-extended`) | Apache-2.0 |

## Not distributed

- No game assets, PAK archives, Lua scripts, license keys or other proprietary
  game data are part of this repository or the APK.
- The app uses the `INTERNET` permission only to check the latest GitHub
  release and download update APKs inside the app, and uses
  `REQUEST_INSTALL_PACKAGES` only to hand a downloaded update to the Android
  package installer. It contains no analytics, ads or tracking.
- The PUBG Mobile Lua transform in `apk/engine/crates/xenora-apk/engine/src/lua_pubg.rs`
  is an independent re-implementation of the inverse of the restore pass
  documented in `yargi-core`. It is an interoperability format helper and is
  not affiliated with or endorsed by the game's publisher. You are responsible
  for how you use it.
