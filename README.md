<div align="center">

<img src="crates/app/assets/logo.svg" alt="" width="96">

# Skylight Control

**One small, native panel for the fans, graphics, screen, battery and lights of your laptop.**

[![Latest release](https://img.shields.io/github/v/release/COPPSARY/skylight-control?label=release&color=1fc7b0)](https://github.com/COPPSARY/skylight-control/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-1fc7b0)](LICENSE)
![Runs on Windows](https://img.shields.io/badge/runs%20on-Windows-informational)

[Website](https://coppsary.github.io/skylight-control.website/) · [Download](#download) · [Laptops](#laptops) · [Install](#install) · [Documentation](#documentation) · [Privacy](#privacy) · [Build](#build) · [Contributing](#contributing) · [Sponsor](https://github.com/sponsors/COPPSARY)

<img src="docs/images/panel.webp" alt="The panel, with readings, fan mode, graphics, screen, charge limit and keyboard light" width="400">

</div>

It waits in the tray, opens with a key, and closes again. It works on its own, and together with
[Skylight](https://github.com/COPPSARY/skylight), the island for the top of your screen.
It was called Armourless until version 0.1.2.

## Features

- **Fan modes:** Silent, Balanced and Turbo, remembered apart for battery and charger.
- **Fan curves:** eight points for each fan and mode, never below what the firmware wants.
- **Graphics:** Eco, Standard and Ultimate. It tells what will happen before it switches.
- **Screen:** refresh rate and overdrive.
- **Battery:** stop charging at 60 or 80%, and see how much of the first capacity is left.
- **Keyboard light:** effects, any colour, speed and brightness.
- **Power:** a cap for a cooler laptop, and what should happen when you plug in or unplug.
- **Laptop keys:** M4 opens the panel, Fn+F5 changes the mode, M3 mutes the microphone. A short message confirms it.
- **Drivers:** finds updates for ASUS laptops. You decide what to download.
- **Accessories:** some mice, keyboards and headsets, [still experimental](COMPATIBILITY.md).

| Fan curves | It asks first | Lights |
|:---:|:---:|:---:|
| <img src="docs/images/details.webp" alt="Details with the power limit and the fan curve" width="260"> | <img src="docs/images/confirm-gpu.webp" alt="The question before the graphics card is turned off" width="260"> | <img src="docs/images/lighting.webp" alt="Keyboard light with effects and colours" width="260"> |

It is written in Rust, with no browser inside. The setup is 2 MB. The panel takes about 23 MB of memory
while it is open, and about 9 MB while it waits in the tray.

## Laptops

| Laptop | Fans, graphics, charge limit, keyboard light | Power mode, processor boost, screen, battery health, microphone, sound |
|---|---|---|
| ASUS ROG and TUF | Whatever the firmware offers | Yes |
| Acer Nitro and Predator, Alienware and Dell G, HP, OMEN and Victus, Lenovo Legion and LOQ | Modes and sensors. On Lenovo also graphics, overdrive and battery care. Made from their firmware, and not yet tried on a real one | Yes |
| Other makers | Not yet, being built | Yes, where Windows offers it |

A control only appears if the laptop has it. [COMPATIBILITY.md](COMPATIBILITY.md) has the details.
[Tell what works on yours](https://github.com/COPPSARY/skylight-control/issues/new?template=laptop.yml).

## Download

| | Windows | Linux |
|---|---|---|
| **File** | [SkylightControlSetup.exe][exe] | Being built. It starts there, but has no window yet |
| **Needs** | Windows 11, or Windows 10 from version 2004 | |
| **Processor** | Intel or AMD, 64-bit | |

[All releases](https://github.com/COPPSARY/skylight-control/releases). Each one lists the SHA-256 of its file.

## Install

Open [SkylightControlSetup.exe][exe] and choose **Install**. It needs no administrator rights and nothing
else, not even Skylight. On Acer, Dell, HP and Lenovo laptops the panel then offers **Set up**: their firmware only
listens to an administrator, so Windows asks once. Windows may warn you, because the setup is not signed: compare the SHA-256 with
the one in the release, then choose **More info** and **Run anyway**.

If you have Armourless, the setup replaces it and keeps your settings.

[Full Windows guide](docs/windows.md): updating, removing, files, problems

## First steps

| Do this | To |
|---|---|
| Press M4, click the tray icon, or Ctrl+Shift+F12 | Open or close the panel |
| Fn+F5, or Ctrl+Shift+F5 | Next fan mode |
| M3 | Mute the microphone |
| Click the sliders at the top of the panel | Details: curves, services, readings, settings |
| Right-click the tray icon | Run on startup, and quit |

The [user guide](docs/guide.md) has the rest.

## Documentation

| Using it | |
|---|---|
| [User guide](docs/guide.md) | Panel, modes, curves, battery, lights, keys, commands |
| [Windows](docs/windows.md) | Install, update, remove, files, problems |
| [With Skylight](docs/skylight.md) | What the two do together, and how to connect them |
| [Compatibility](COMPATIBILITY.md) | What was tried on which hardware |

| Working on it | |
|---|---|
| [Building](docs/building.md) | Tools, folders, tests, publishing a version |
| [Contributing](CONTRIBUTING.md) | How to help, and what matters here |
| [Security](SECURITY.md) | Reporting a problem privately |

## Privacy

There is no account, no telemetry and no automatic crash report. Your settings are one file on your laptop.

**Microphone.** The app reads whether it is muted. It never records sound.

**Updates.** Opening the panel can ask GitHub for the newest version, at most every six hours. An update is
downloaded after your click, and only installed if it is signed with the key of this project.

**Drivers.** On ASUS laptops the app asks ASUS support for new drivers once a day. That request holds the code
of your model and a number for your version of Windows. You can turn it off under Updates.

**Skylight.** If you connect the two, they talk on this computer only.

## Build

You need [Rust](https://rustup.rs) with the MSVC toolchain and the Windows 11 SDK.

```sh
git clone https://github.com/COPPSARY/skylight-control.git
cd skylight-control
cargo build --release -p control-app
cargo run -p control-app --features preview -- --try
```

The last line opens the panel with made-up data and changes nothing on your laptop.
[Building](docs/building.md) has the setup, the tests and how a version is published.

## Contributing

Bug reports, laptop reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) tells how.
[Open an issue](https://github.com/COPPSARY/skylight-control/issues/new/choose), but report security problems
privately, as [SECURITY.md](SECURITY.md) describes.

## Support

If Skylight Control is useful to you, you can [sponsor COPPSARY on GitHub](https://github.com/sponsors/COPPSARY),
which helps us keep working on it. It is optional, and a star or a report about your laptop helps too.

## License

[GPL-3.0-only](LICENSE), as parts of the hardware code are based on [G-Helper](https://github.com/seerge/g-helper).
`crates/glass` is under the MIT License. The font is Inter, under the SIL Open Font License.

Names and marks of other products belong to their owners. Skylight Control is not made or endorsed by the makers
of the laptops and accessories it works with.

[exe]: https://github.com/COPPSARY/skylight-control/releases/latest/download/SkylightControlSetup.exe
