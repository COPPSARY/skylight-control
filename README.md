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

## Current implementation

The dashboard and compact panel use dark appearance only. Settings offers full refraction or reduced effects. Short CSS transitions use opacity and transforms; reduced-motion disables animation. Hardware polling pauses while the document is hidden.

Native read-only detection was exercised on the M16 GU604VI: model, AC source, battery percentage, CPU temperature, and both fan speeds returned readings. GPU temperature, firmware preset, and charge-limit readback were unavailable on this machine. Those controls remain disabled. Firmware writes are experimental, require fresh confirmation, and have not been physically tested. Advanced tuning, graphics routing, lighting, automation, broader model support, hidden-webview teardown, and release packaging remain unfinished.

Use `cargo run --manifest-path src-tauri/Cargo.toml -- --diagnostics` for a single read-only snapshot. No settings are changed by diagnostics or tests.

## Product website

`site/` is an independent Vite project with its own package manifest and lockfile. See [website setup and Vercel instructions](site/README.md). Use `npm --prefix site ci`, then `npm run site:dev` from this directory, or run `npm ci` and `npm run dev` inside `site/`. The website runs at http://localhost:1421; the app preview runs at http://localhost:1420.

Browser regression checks: `npm run test:browser` (requires locally installed Google Chrome). Tests launch a separate headless browser and do not use your open browser. App and website Vite caches are isolated to avoid missing optimized dependency modules when both servers run.

## Services, setup, and panel key

The Windows app offers a first-run setup review and a Services page. Setup saves a local snapshot of readable device settings and service status after confirmation. It cannot yet import all existing profiles or replace the vendor control app; removal is blocked until replacement coverage is validated. Protected or encrypted vendor configuration is not decoded or bypassed.

Service Start/Stop is restricted to a described utility allowlist. Every change requires confirmation and a Windows UAC prompt for an on-demand helper. Startup configuration is never changed. Input, optimization, shared integration, certificate, driver and unknown services cannot be stopped here. No live service changes were performed during development tests.

M4/control-key toggling subscribes to ASUS WMI events without polling the keyboard. The M16 control-key event (56), Flow Z13 side key (95 on Z13), and ProArt key (139 on ProArt) are scoped explicitly. Physical key delivery still needs validation on each model. Ctrl+Shift+F12 is the fallback; Ctrl+Alt+F12 is available under Lighting & Keys. The app must stay running in the tray. Existing vendor software may also respond; Armourless does not silently disable it. Launching another instance activates the existing app.

The mini panel is organized around controls with inline sensor readings. Scrolling is contained within the content pane; the title bar stays fixed. The design uses a flat dark background and clear content surfaces, with glass restricted to controls for readability.
