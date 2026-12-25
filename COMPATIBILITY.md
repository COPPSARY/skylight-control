# What works on which laptop

This is about version 0.2.0 on Windows. Fans, graphics mode, charge limit, keyboard light and the laptop keys go through the driver of ASUS laptops (ATKACPI), so for now they work on ROG and TUF models. Lenovo Legion, HP Omen, Dell and Alienware, Acer Predator, MSI, Razer Blade and Gigabyte are being built, and so is Linux.

On any laptop, the panel shows what Windows offers by itself: refresh rate, battery level and health, microphone, sound, and the accessories below.

**Verified** means the listed behavior passed on physical hardware. **Partial** means only some operations have passed. **Experimental** means protocol or interface work exists and physical acceptance is pending. **Unsupported** means Skylight Control offers no configuration commands for that device or connection.

| Hardware | Status | Scope |
| --- | --- | --- |
| ROG Zephyrus M16 GU604VI, BIOS 313, Windows build 26300 | Verified for detection | Read the board, BIOS, Windows build, installed hardware IDs and driver versions. The live ASUS catalog returned 52 files. Version 314 appeared once in Available across two BIOS formats. Wi-Fi 24.50.0.4 and Bluetooth 24.40.10.3 matched. |
| GU604VI updates | Partial | Local comparison, manual checks, daily schedule and offline cache. Download integrity and schedule logic have automated coverage. A complete live download and a full sleep and wake cycle still need testing. |
| GU604VI built-in keyboard, USB 0B05:19B6 | Partial | Recorded both internal FF31 descriptors. Brightness uses report 5A and Aura uses 5D. Confirm lighting writes again with external devices attached. The controls of 0.1.2 were confirmed by hand. The program was rewritten for 0.2.0, and its writes to the hardware still need the same round. |
| ROG Harpe Ace Mini, USB 1B63 or Omni 1ACE with paired ID 1B65 | Experimental | DPI stages, polling up to 1000 Hz, lighting, power, profiles and local backups. Validation builds add remapping, media keys, F13–F16 for shortcut assignment, lift-off distance and angle snapping. Left click is protected. |
| ROG Azoth, USB 1A83, receiver 1A85 or Omni 1ACE with paired ID 1A85 | Experimental | Battery, sleep, lighting presets and profiles. Validation builds add OLED, low-battery settings and ANSI key mapping with per-key colors. Fn and alternate layers have no verified mapping protocol. |
| Razer DeathAdder Elite, DeathAdder V2, Viper and Viper Ultimate, USB or 2.4 GHz receiver | Experimental | DPI, polling rate, logo lighting and buttons with readback. Close Synapse first, because it holds the HID interface. |
| Razer Hammerhead HyperSpeed for PlayStation RZ12-038203, Bluetooth | Experimental | Windows playback and microphone level, mute, stereo balance and battery when Windows reports it. Equalizer, noise cancellation, lighting and gestures are set in Razer Audio. Windows exposes no Bluetooth command path for them. |
| soundcore Space Q45 A3040, Bluetooth | Experimental | Noise control, equalizer, buttons, prompts, auto power off, dual connection and LDAC through the headset protocol, plus Windows audio levels. Not yet tested on a physical headset. |
| Other Bluetooth accessories | Partial | ASUS accessories are identified when Windows exposes the exact product name and vendor ID. Use a supported USB connection for configuration. |
| Other Windows audio devices | Partial | Volume and mute through Windows. |
| Other ASUS, AULA and Razer accessories | Unsupported | No configuration commands. |

The HID revision shown in the UI is the USB device release number. A receiver can expose its own revision. No accessory firmware version is inferred from that number. Local profile identity follows the current Windows device interface, so changing ports or connection types can produce separate settings. Backups cover readable values and settings previously saved by the app. Changes to write-only fields made in other software cannot be backed up. Restore defaults stages the presets of the app for review. It does not factory-reset a device.

## Checks, privacy and storage

The tray uses the official ASUS ROG support catalog for the board code and Windows OS ID. Driver matching stays local. Packages without a reliable version comparison never contribute to the badge. Automatic checks and notifications default on and can be disabled separately. A failed check preserves the last success and automatic retries wait 30 minutes. An OS build, model or BIOS change invalidates the cache.

Downloads are user initiated. The Rust backend checks HTTPS destinations, redirects and any ASUS SHA-256 value before saving to Downloads. Use an NTFS Downloads folder that supports Windows zone metadata and hard links. The app never runs a setup it downloaded for the hardware. Its own updates are separate, and signed.

Preferences and opt-in device rules live in `%APPDATA%\SkylightControl\settings.json`. The catalog and per-device backups live under `%LOCALAPPDATA%\SkylightControl\data`. Keep the app running for rules and restoration of transient per-key lighting. The preview with `--try` uses made-up data and changes nothing.

## Validation procedure

1. Run `cargo test --workspace`, and `cargo test -p control-hardware --features hardware-validation` for the experimental controls. The tests that read real hardware or the network are left out unless you add `-- --ignored --nocapture` and their name, such as `live_catalog` or `inspect_interfaces`.
2. For a test on a real device, use `cargo run -p control-app --features control-hardware/hardware-validation`. Record the model, connection, firmware, keyboard layout and Windows build. Remove serial numbers and device paths from shared results. Capture sanitized reports for regression tests.
3. Back up a spare profile. Test each advertised change, Cancel, readback, restore, profile switching and primary-click protection. Check that laptop brightness and effects leave both accessories alone.
4. Exercise multiple identical devices, shared receiver slots, receiver re-pairing, removal during save, sleep, resume, and reconnect. Check battery alerts, dimming, synchronization and profile-on-connect independently. Confirm unchanged settings generate no further onboard writes.
5. Quit the app, unplug and reconnect, then inspect settings independently before relaunch. Record which values persist and which require the tray. Only promote tested controls and connections after these checks.
6. Test offline startup, a failed refresh, an overdue wake, notification deduplication, and a user-selected download. Check CPU and memory with the panel closed and test at multiple Windows display scales.

## Protocol references and fixtures

The ASUS report formats, product IDs and Azoth layout are based on the GPL-3.0 [G-Helper peripheral implementation](https://github.com/seerge/g-helper/tree/main/app/Peripherals) by seerge and contributors, including the [Harpe Ace Mini](https://github.com/seerge/g-helper/blob/main/app/Peripherals/Mouse/Models/HarpeAceMini.cs), [Azoth](https://github.com/seerge/g-helper/blob/main/app/Peripherals/Keyboard/Models/Azoth.cs) and [internal Aura controller IDs](https://github.com/seerge/g-helper/blob/main/app/USB/AsusHid.cs).

`crates/hardware/fixtures` contains reduced official [GU604VI driver](https://rog.asus.com/support/webapi/product/GetPDDrivers?website=global&model=GU604VI&cpu=GU604VI&osid=52&systemCode=rog) and [BIOS](https://rog.asus.com/support/webapi/product/GetPDBIOS?website=global&model=GU604VI&cpu=GU604VI&osid=52&systemCode=rog) responses and two recorded internal HID report descriptors. Accessory packet tests currently use synthetic inputs.
