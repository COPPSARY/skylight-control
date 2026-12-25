# Contributing

Bug reports, laptop reports, ideas and pull requests are welcome. For anything large, please open an
issue first, so nobody works on something that does not fit.

The most useful report is about your laptop:
[tell what works on it](https://github.com/COPPSARY/skylight-control/issues/new?template=laptop.yml).

## Build and test

[Building](docs/building.md) lists what you need. Then:

    cargo test --workspace --locked
    cargo clippy --workspace --all-targets --features control-app/preview
    cargo run -p control-app --features preview -- --try

The last one opens the panel with made-up data. It changes nothing on your laptop, so it is the
safest way to work on the look. Without `--try`, quit the installed app first.

## Where things are

| Folder | For |
|---|---|
| `crates/glass` | Draws glass, text and icons, and holds the springs. It is under the MIT License |
| `crates/core` | Settings, limits, commands and the connection to Skylight |
| `crates/hardware` | Talks to the laptop and its accessories |
| `crates/app` | Tray, panel, messages and windows |
| `packaging/windows` | The setup, and its test on a clean Windows |

## What matters here

- **Safe for the hardware.** Read a value back after writing it. Never go below what the firmware
  wants, and never write to a register nobody has documented or tried.
- **It asks first.** Anything that can close apps, needs a restart or limits performance says what
  will happen and waits for a yes.
- **Say what you tried.** A change to hardware controls names the models it was tried on. What was
  not tried is called experimental in [COMPATIBILITY.md](COMPATIBILITY.md).
- **Small and quiet.** It is always open, so it should do almost nothing at rest. Measure changes
  that add a timer, a thread or a dependency.
- **Private.** No account and no telemetry. Anything new that goes over the network needs a line
  under "Privacy" in the README.
- **Plain words** in the interface, the comments and the documentation.

The code is not formatted with `cargo fmt`. Please follow the style around your change, and do not
reformat other lines.

## Licence

Skylight Control is under the [GPL-3.0-only](LICENSE), and `crates/glass` under the MIT License. By
contributing you agree that your work is too.
