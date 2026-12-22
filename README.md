# Armourless

Armourless is a lightweight, open-source Windows 11 control panel for ASUS laptops. Switch fan modes, set a battery charge limit, adjust keyboard lighting and manage graphics from the tray or keyboard.

[Download for Windows](https://armourless.vercel.app/download) · [Compatibility](https://armourless.vercel.app/compatibility) · [Code signing policy](https://armourless.vercel.app/code-signing) · [Privacy policy](https://armourless.vercel.app/privacy) · [Windows builds](https://github.com/nithkidd/Armourless/actions/workflows/windows.yml)

![Armourless control panel and fan curves](site/public/shots/details.png)

## Install and remove

Download from [GitHub Releases](https://github.com/nithkidd/Armourless/releases). The installer has no Windows publisher signature. If you use v0.1.0, install the latest release once to enable future in-app updates. Check the SHA-256 on the download page before running the installer. Press M4 or click the tray icon to open the panel. Uninstall through Windows Settings → Apps → Installed apps. Hardware settings can persist after removal.

The initial test device is the ROG Zephyrus M16 GU604VI. Controls depend on model and firmware. Save your work before switching graphics modes. Some changes close apps or require a restart.

## Code signing policy

Armourless is seeking SignPath Foundation support. No certificate has been granted. The [code signing policy](https://armourless.vercel.app/code-signing) describes the proposed signing process. [@nithkidd](https://github.com/nithkidd) maintains the project, reviews outside contributions and manually approves signing requests. In-app update signatures are separate from Windows code signing.

## Contributing

Use [GitHub Issues](https://github.com/nithkidd/Armourless/issues) for reproducible bugs. Include your model, Windows version, app version and steps to reproduce. Remove personal data and serial numbers. For changes, open a pull request and describe your tests. Hardware-specific changes should identify the models tested and any limits. All outside contributions require maintainer review.

## Development

Install Node.js 22, Rust (MSVC), Microsoft C++ Build Tools and WebView2. Run `npm ci` and `npm run tauri dev`. Use `npm run dev` for a browser preview with simulated data. Build with `npm run tauri build`. Run `npm test` for Rust tests and `npm run test:browser` with Chrome and the site dependencies installed for browser tests.

The [Next.js website](site/README.md) has its own lockfile. Run `npm --prefix site ci` and `npm run site:dev`.

## Hardware updates and accessories

Development builds check the ASUS support catalog for the local model and Windows version. Open **Updates** for the last successful check, manual refresh, local driver comparisons and notification preferences. Checks run daily by default, including startup and wake when overdue. Only confirmed newer versions contribute to the badge. Selecting a download saves the file to Downloads without running it. The signed Armourless updater remains separate.

**My devices** shows compatible ASUS and Razer accessories, the Razer Hammerhead HyperSpeed for PlayStation and the soundcore Space Q45, with opt-in automation. See the [compatibility matrix and hardware test procedure](COMPATIBILITY.md) for model limits, privacy, and experimental controls. The browser preview uses simulated devices.

## Windows updates

Starting with 0.1.1, the panel checks GitHub Releases for a newer signed build. The user chooses Update and confirms the app restart. The current-user NSIS update runs silently. Older versions need a one-time installation of an updater-enabled build.

For each release, increment the version in package.json, package-lock.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock and src-tauri/tauri.conf.json. Run `npm run release:windows` on the Windows x64 signing machine. Keep the private signing key at `%USERPROFILE%\.tauri\armourless.key` and its matching .pub file together. Back them up securely outside the repository. Losing the private key prevents updating existing clients.

Publish the generated setup executable and latest.json from `src-tauri/target/release/bundle/nsis` together in a stable GitHub release tagged `v<version>` in nithkidd/Armourless. The manifest embeds the signature. Mark the release latest after attaching both files. Keep the website download version, size and SHA-256 synchronized with the published executable.

## License

[GPL-3.0-only](LICENSE). Dependencies retain their respective licenses. Armourless is an independent project with no affiliation with ASUS.
