# Armourless

A focused ASUS laptop utility built with Rust, React, and Tauri 2. Windows 11 is the initial target.

## Development

Install Node.js, Rust (MSVC), Microsoft C++ Build Tools, and WebView2. Run `npm install`, then `npm run tauri dev`. Use `npm run dev` for a browser-only interface; hardware values remain unavailable there.

Checks: `npm run build`, `npm test`, and `cargo test --manifest-path src-tauri/Cargo.toml`.

## Delivery sequence

1. Project foundation and reproducible build.
2. Neutral glass dashboard and compact panel, accessibility, honest availability states.
3. Native read-only device detection, telemetry, window and tray lifecycle.
4. Validated hardware adapters, sensitive-action confirmations and core controls.
5. Automation, model coverage, performance measurements and packaging.

Each completed step is verified, committed, and pushed separately. Initial hardware target: Zephyrus M16 GU604VI. Other models require feature-level validation. No compatibility or performance claim is made before measurement.

## Safety and design

Sensitive changes require a fresh explanation and confirmation every time. Unsupported controls never simulate successful changes. Firmware remains responsible for cooling by default. Neutral materials and monochrome icons take priority over colored tiles; color communicates status only.

Licensed under GPL-3.0-only. See LICENSE. Dependencies retain their respective licenses.
