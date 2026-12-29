# Building

## What you need

| For | Tools |
|---|---|
| The program | [Rust](https://rustup.rs) with the MSVC toolchain, and the Windows 11 SDK |
| The setup | Also Node 22 or newer, and [NSIS 3](https://nsis.sourceforge.io) |
| The Linux tests from Windows | Also Docker |

## Commands

| Command | What |
|---|---|
| `node scripts/test.mjs` | All tests that need no hardware, side by side |
| `cargo run -p control-app --features preview -- --try` | The panel with made-up data. It changes nothing |
| `cargo build --release -p control-app` | `target/release/skylight-control.exe` |
| `node scripts/setup.mjs` | `target/setup/SkylightControlSetup.exe` |
| `node scripts/setup.mjs --plugin` | `target/setup/control`, the folder that comes with Skylight |
| `node scripts/linux.mjs` | The tests on Linux, in Docker |
| `python -I tools/firmware/library.py <empty folder> crates/hardware/data` | Brings the device library up to date |

Tests that read real hardware or the network are left out. [COMPATIBILITY.md](../COMPATIBILITY.md#validation-procedure)
tells how to run them.

## Folders

| Folder | What |
|---|---|
| `crates/glass` | Draws the glass, text and icons, and holds the springs |
| `crates/core` | Settings, limits, commands and the Skylight plugin |
| `crates/hardware` | Talks to the laptop and its accessories |
| `crates/app` | Tray, panel and messages |
| `crates/hardware/data` | The device library: which model understands what |
| `tools/firmware` | Makes the device library from public sources |
| `packaging/windows` | The setup, and its test on a clean Windows |
| `packaging/plugin` | What Skylight shows about it, and its settings there |

## Publish a version

1. Set the version in `Cargo.toml` and push. GitHub builds the setup, updates the last Armourless with it, and
   removes it again.
2. Fetch that setup: `gh run download <run> -n SkylightControlSetup -D target/setup`
3. `npm ci`, then `node scripts/release.mjs`. It signs the setup and writes `latest.json`. The key is in
   `%USERPROFILE%\.tauri\armourless.key`. Keep a copy somewhere safe: without it, no installed copy takes another update.
4. Attach both files to a release with the tag `v<version>`, and mark it as the latest.
