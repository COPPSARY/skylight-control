<img src="crates/app/assets/logo.svg" width="96" alt="">

# Skylight Control

Fan modes, graphics, screen, battery and lights of your laptop, in one small panel. It works on its own, and as a plugin of [Skylight](https://github.com/COPPSARY/skylight).

[Download for Windows](https://github.com/COPPSARY/skylight-control/releases/latest) · [What works on which laptop](COMPATIBILITY.md) · [Report a problem](https://github.com/COPPSARY/skylight-control/issues)

![The panel](site/public/shots/panel.png)

- **Native and small.** Written in Rust, with no browser inside. The setup is 2 MB. The panel takes about 23 MB of memory while it is open, and about 9 MB while it waits in the tray.
- **Made for keys.** M4 opens the panel, Fn+F5 changes the mode, M3 mutes the microphone. A short message at the top of the screen says what happened.
- **It asks first.** Anything that can close apps, needs a restart or stops a service tells you what will happen, and waits for your yes.
- **No account and no tracking.** Your settings stay on your laptop.

It was called Armourless until version 0.1.2.

## Which laptops

Version 0.2.0 is for Windows 11, and Windows 10 from version 2004, on 64-bit Intel and AMD processors.

| Laptop | Fans, graphics, charge limit, keyboard light | Screen, battery health, microphone, sound |
| --- | --- | --- |
| ROG Zephyrus M16 GU604VI | Yes, this is the laptop it is tested on | Yes |
| Other ASUS ROG and TUF laptops | Whatever the firmware offers | Yes |
| Other makers | Not yet, being built | Yes, where Windows offers it |

A control only appears if the laptop has it. [COMPATIBILITY.md](COMPATIBILITY.md) has the details, also for mice, keyboards and headsets. Linux is being built. The program starts there, but has no window yet.

## Install

1. Download `SkylightControlSetup.exe` from the [latest release](https://github.com/COPPSARY/skylight-control/releases/latest) and open it.
2. The setup is not signed for Windows, so it may warn you. Compare the SHA-256 with the one in the release, then choose **More info** and **Run anyway**.
3. Click **Install**. It needs no administrator rights and nothing else, not even Skylight.

If you have Armourless, the setup replaces it and keeps your settings. Armourless 0.1.1 and 0.1.2 also offer the update in their panel.

New versions show up in the panel under **Updates**. Nothing is installed before you click. To remove the app, use Windows Settings, Apps, Installed apps. What you set on the laptop itself, such as the charge limit, stays.

## With Skylight

Open the panel, then **Details**, **Settings**, and turn on **Show in Skylight**. Then turn the plugin on in Skylight's own settings. Its island gets a card with the mode, temperatures, fans and battery, and buttons to change the mode. This needs a version of Skylight with plugins.

## From the command line

```
skylight-control show                 opens the panel
skylight-control set mode silent      silent, balanced or turbo
skylight-control set gpu eco          eco, standard or ultimate, asks in the panel first
skylight-control status               everything it knows, as JSON
```

## Build it

You need Rust and, for the setup, Node 22 and [NSIS 3](https://nsis.sourceforge.io).

```
cargo test --workspace
cargo run -p control-app --features preview -- --try     the panel with made-up data
node scripts/setup.mjs                                   target/setup/SkylightControlSetup.exe
node scripts/linux.mjs                                   the tests on Linux, in Docker
```

| Folder | What |
| --- | --- |
| `crates/glass` | Draws the glass, text and icons |
| `crates/core` | Settings, limits, commands and the Skylight plugin |
| `crates/hardware` | Talks to the laptop and its accessories |
| `crates/app` | Tray, panel and messages |
| `packaging/windows` | The setup, and its test on a clean Windows |

### Publish a version

1. Set the version in `Cargo.toml` and push. GitHub builds the setup, updates the last Armourless with it and removes it again.
2. Fetch that setup: `gh run download <run> -n SkylightControlSetup -D target/setup`
3. `npm ci`, then `node scripts/release.mjs`. It signs the setup and writes `latest.json`. The key is in `%USERPROFILE%\.tauri\armourless.key`. Keep a copy somewhere safe: without it, no installed copy takes another update.
4. Attach both files to a release with the tag `v<version>` and mark it as the latest.

## Contributing

Bug reports help most with the model, the Windows version and the steps. Leave out serial numbers. For changes to hardware controls, say which models you tried them on.

## License

[GPL-3.0-only](LICENSE), as parts of the hardware code are based on [G-Helper](https://github.com/seerge/g-helper). `crates/glass` is MIT. Skylight Control is not affiliated with the makers of the laptops and accessories it works with.
