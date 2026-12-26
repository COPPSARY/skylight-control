# What works on which device

This is about version 0.2.4 on Windows. On any computer, the panel shows what Windows offers by itself: power mode, processor boost, refresh rate, battery level and health, processor load, memory, graphics card temperature, microphone and sound. Everything else depends on the device.

| Level | Meaning |
| --- | --- |
| **Confirmed** | Tried on the real device |
| **Partial** | Some of it was tried on the real device |
| **Built** | Made from the known protocol and tested without the real device |

## Laptops

| Maker | Level | What |
| --- | --- | --- |
| Acer Nitro and Predator | Built | Silent, Balanced and Turbo, temperatures and fan speeds. Models up to about 2020 only tell the sensors |
| Alienware and Dell G | Built | The modes the firmware lists, G mode included, temperatures and fan speeds. Not every G series laptop has them |
| ASUS ROG and TUF | Partial | Fan modes and curves, graphics mode, charge limit, power limit, panel overdrive, keyboard light and laptop keys, through the driver of ASUS (ATKACPI). Which of them appear depends on the firmware. Updates from the ASUS catalog |
| HP | Built | The thermal modes of the BIOS, on models that have them. OMEN and Victus: their own modes for the boards that are known, processor temperature and fan speeds. Four boards that forget their mode after two minutes are left out |
| Lenovo Legion, LOQ, IdeaPad Gaming and Slim Pro | Built | Silent, Balanced and Turbo, graphics mode, panel overdrive, battery care, temperatures and fan speeds. On battery some of them refuse Turbo |
| Other makers | Built | What Windows offers on any computer, and the support page of the maker. Their own fan modes, charge limits and lights are being built: Gigabyte, MSI, Razer and more |

Acer, Dell, HP and Lenovo were made from the firmware tables of 29 laptops in [linuxhw/ACPI](https://github.com/linuxhw/ACPI), and the calls were tried in an ACPI simulator with tables of these makers. Nobody has tried them on a real laptop yet, so [tell us](https://github.com/COPPSARY/skylight-control/issues/new?template=laptop.yml). Their firmware only listens to an administrator, which is why the panel offers to set up a helper first. [Windows guide](docs/windows.md) tells what it is.

## Accessories

| Device | Connection | Level | What |
| --- | --- | --- | --- |
| Logitech mice, keyboards and headsets that speak HID++, G and MX included | USB, Bluetooth and receivers (Bolt, Unifying, Lightspeed, Nano) | Built | Each tells what it can do: DPI, polling, light, battery, scroll wheels, Fn row, key light, sidetone. With onboard memory also profiles, DPI stages and buttons, with readback. Older ones show their battery |
| Keyboards with VIA firmware, as most made with QMK have: 2,064 known models, among them Keychron, Akko and MonsGeek | USB | Built | Every key on every layer, effects, colour, speed and brightness, with readback. One that is not in the library gets its light |
| Keyboards with Vial firmware: any of them, as each describes itself. The 634 in its source were tried in a simulation | USB | Built | Every key on every layer, in the layout that is chosen on the keyboard, effects, colour, speed and brightness, with readback. Macros, tap dance and combos stay as they are. The restart key can only be placed with Vial itself |
| Mice with a Compx or Areson chip: [487 entries](crates/hardware/data/compx.txt) of ATK, VXE, VGN, Pulsar, Lamzu, Zaopin, Scyrox, GravaStar, Teevolution and Attack Shark, Endgame Gear OP1we and XM2we, AQIRYS Polaris, ZET Gaming Edge Air, Redragon M686, M719 Pro, M901P, M913, M914, M933 and M991 | USB, 2.4 GHz | Built | What each has: battery, polling up to 8 kHz, DPI stages, buttons with shortcuts, lift-off distance, motion sync, ripple control, click delay, sleep, profiles and light, with readback. One that is not in the list gets its battery, polling and buttons. Each value carries a check in the mouse, and one that does not fit is not offered. |
| Newest mice of ATK and VXE, "NK" and "+" models among them: [83 models](crates/hardware/data/atk.txt) | USB, 2.4 GHz | Built | Battery, DPI for each stage, polling up to 8 kHz, lift-off distance, motion sync, angle snapping, ripple control, sleep and click delay with readback. Its buttons and the number of stages are not offered, as nobody has written down how it keeps them |
| Attack Shark X11, X6 and M3, VortexSeries IGNIX F3 Pro | USB, 2.4 GHz | Built | Battery, polling, buttons with shortcuts, sleep and click delay. X11 and F3 Pro also DPI stages, angle snapping and ripple control, F3 Pro lift-off distance and motion sync, X11 and X6 the light. The receiver of these stops moving the pointer when it is told things too quickly, so settings are read once with long pauses and a change takes a few seconds. Each change counts once the mouse says that it took it |
| Other mice with a Beken chip: Attack Shark R1, X1, X3, X8, G3, V3 and V6, Delux M600 Pro and M800 Mini and more, [52 in the list](crates/hardware/data/beken.txt) | USB, 2.4 GHz | Built | Name and battery |
| Rapoo mice of the VT and ESM kinds: VT0 to VT9 with their Air, MAX, PRO and MASTER versions, [79 models](crates/hardware/data/rapoo.txt) | USB, 2.4 GHz | Built | Battery, DPI stages, polling, motion sync, angle snapping, ripple control, sleep, click and release delay. All but the first VT3 Pro and VT9 Pro also buttons with shortcuts and the sensor angle, those with a 3950 or 3955 sensor also lift-off distance and glass mode. VT1 SE, VT7 SE, VT2 RT and VT2 Ultra V2 work in another way and are not covered |
| MCHOSE A7 Ultra, A7 V2 and L7 mice, each with its Pro, Pro+, Ultra and Ultra+ versions | USB, 2.4 GHz | Built | Battery, DPI stages, polling, buttons with shortcuts, motion sync, angle snapping, ripple control, sensor angle, sleep, click delay, and lift-off distance on the Ultra ones and the L7 Pro+ |
| MCHOSE A5 V3, A7 V3, K5, K7 V2, R7 Ultra, V7, G3 V3 and G3 V2 mice | USB, 2.4 GHz | Built | The same without buttons, and glass mode on those with a better sensor |
| Darmoshark M2 SE, M2 Ultra, M3 Ultra, M3 Micro V2 and V2S, M4, M5 V2 and V2S, M5 Air V2 and V2S, M6, M6 Ultra, M9, M9 Pro and AIR28 mice | USB, 2.4 GHz | Built | Battery, DPI stages, polling, buttons, lift-off distance, motion sync, angle snapping, ripple control, sensor angle, high speed mode, sleep, click delay |
| Darmoshark M3 Pro and N5 mice | USB, 2.4 GHz | Built | Battery |
| Keychron G3 Air and LM7 Air mice | USB, 2.4 GHz | Built | The same as the Darmoshark M5 V2 |
| Keychron M2, M3, M3 Mini, M4 and M6 4K mice | USB, 2.4 GHz | Built | Battery, DPI stages, polling, lift-off distance, motion sync, angle snapping, ripple control, sleep, click delay |
| Orbital Pathfinder and Pathfinder V2 mice | USB, 2.4 GHz | Built | The same, with the sensor angle and high speed mode |
| Lamzu Inca, Maya, Maya X, Thorn, Tachi, Paro Aurora, Atlantis Mini, Atlantis OG Champion, Orcus and others with Lamzu's own number | USB, 2.4 GHz | Built | Battery, DPI stages, polling, buttons with shortcuts, lift-off distance, motion sync, angle snapping, ripple control, sensor angle, competitive mode, sleep, click delay. Whatever a model does not answer to is not shown |
| WLmouse Beast X, X Pro, X V2, G, Mini, Mini Pro, Max and Miao, Huan, Strider, Sword X and Ying mice | USB, 2.4 GHz | Built | The same, and a high speed mode |
| G-Wolves HTX, HTX Mini, HTXU, HTS Plus, HTS Ultra, HT-S2, HTR, HTM Plus, HSK, Fenrir, Fenir Max and VUK mice | USB, 2.4 GHz | Built | Battery, DPI stages, polling, buttons, lift-off distance, motion sync, angle snapping, sleep, and click delay on the older ones |
| Attack Shark R5 Ultra, R6 and R8, CRDRAKO KO-ONE, Hitscan Hyperlight X and N, LunaFury LUNA33 and TYPE33, RAWM Leviathan V4 GT, Unius Black Lotus, Vancer Akitsu mice | USB, 2.4 GHz | Built | Battery, DPI stages, polling, buttons with shortcuts and the settings of the sensor |
| Pwnage StormBreaker V2, StormBreaker Max CF and Trinity CF mice | USB, 2.4 GHz | Built | Battery, DPI stages, polling and the settings of the sensor |
| Glorious Model O 2 Pro and D 2 Pro 4K/8K mice | USB, 2.4 GHz | Built | Battery. The mouse cannot be asked for its settings |
| Other ASUS accessories | Bluetooth | Partial | Recognised when Windows tells the exact name and maker. Use USB to set them up |
| Other sound devices | Any | Partial | Volume and mute through Windows |
| Mice with a SinoWealth chip: Dream Machines DM5 Blink, G-Wolves Hati HT-M, Genesis Xenon 770, Glorious Model D, Model O and Model O Eternal, Machenike M620, Mad Dog GM905, Marvo Scorpion G961, T-Dagger Imperial and Lieutenant, and others with the same chip | USB | Built | DPI stages, polling up to 1000 Hz, light, buttons, with readback. Macros and what is not known stay as they are |
| Razer Hammerhead HyperSpeed for PlayStation | Bluetooth | Built | Level, mute, balance, and battery when Windows reports it. The rest is set in the phone app, as Windows has no way to reach it |
| Razer mice, keyboards, laptop keyboards, mats and docks: [242 models](crates/hardware/data/razer.tsv) | USB, 2.4 GHz | Built | What each model has: DPI for each direction, polling up to 8 kHz, light, brightness and battery. Close Synapse first, because it holds the device |
| Redragon mice with a cable: M602 and M607 Griffin, M709 Tiger, M711 Cobra, M715 Dagger, M719 Invader, M721 Pro Lonewolf 2, M908 Impact, M990 Legend, and light and polling of 14 more | USB | Built | Five profiles, polling up to 1000 Hz, light and buttons, and DPI stages where the numbers of the model are known, with readback. Nothing is offered when the memory of the mouse does not look the way it should |
| Redragon M811 PRO | USB, 2.4 GHz | Built | DPI, buttons and battery, with readback. Other wireless mice with this chip show their battery |
| ROG Azoth | USB, 2.4 GHz | Built | Battery, sleep, light and profiles. Validation builds add the screen, the low-battery warning, key mapping and a colour per key. The Fn layers have no known protocol |
| ROG Harpe Ace Mini | USB, 2.4 GHz | Built | DPI stages, polling up to 1000 Hz, light, power, profiles and backups. Validation builds add button mapping, lift-off distance and angle snapping. The left button always stays a click |
| soundcore Space Q45 | Bluetooth | Built | Noise control, equalizer, buttons, prompts, auto power off, two devices at once, LDAC and levels |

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

The laptop protocols are facts from the firmware tables themselves and from the Linux drivers for them (`hp-wmi`, `alienware-wmi`, `acer-wmi`, `lenovo/wmi-*`, `ideapad-laptop`). The code is our own. The commands of Lenovo's battery driver were compared with [LenovoLegionToolkit](https://github.com/BartoszCichecki/LenovoLegionToolkit) (GPL-3.0).

The device library in `crates/hardware/data` is made by `tools/firmware/library.py` from public sources. Each file names its source in the first line. The settings of mice with a SinoWealth chip are described by libratbag, [MouseFlash](https://github.com/Mason363/MouseFlash) and [Wyrm](https://github.com/Maxwegy/wyrm) (all MIT). Those with a Compx or Areson chip by [vgn-tools](https://github.com/D4n13l3k00/vgn-tools) (MIT), [lamzu-cfg](https://github.com/LeadSun/lamzu-cfg) (Apache-2.0), OpenRGB, mouse_m908 and [OpenMouse](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0, only its facts were used). Those of Lamzu, WLmouse, G-Wolves, Hitscan and Pwnage mice by OpenMouse and [ClickSync](https://github.com/Nuitfanee/ClickSync). Those of Darmoshark, Orbital and Keychron mice by OpenMouse, and by [Cheddar](https://github.com/Wachitugo/cheddar) (MIT) for the older Darmoshark. Those of MCHOSE mice by [mchose-linux](https://github.com/alexfrih/mchose-linux) (MIT) and OpenMouse. Those of Rapoo mice by [rapoo-software-linux](https://github.com/pedro3z0/rapoo-software-linux) and mousectl (both MIT), OpenMouse and ClickSync. Those with a Beken chip by [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver), [ATKsoft](https://github.com/grivia0/ATKsoft), [mousectl](https://github.com/D3m0nZOnFire/mousectl), [Cheddar](https://github.com/Wachitugo/cheddar) (all MIT) and OpenMouse. Those of the newest ATK and VXE mice by [atkctl](https://github.com/cobanov/atkctl) (MIT) and OpenMouse. Those of Redragon mice by [mouse_m908](https://github.com/dokutan/mouse_m908) (GPL-3.0) and [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later). Logitech needs no list. Its messages are described by [libratbag](https://github.com/libratbag/libratbag) (MIT) and [Solaar](https://github.com/pwr-Solaar/Solaar), of which only facts are used. `via.z` is packed and holds names, key positions and effects from the [VIA definitions](https://github.com/the-via/keyboards), under GPL-3.0. Vial keyboards need no list either. Their messages are those of [vial-qmk](https://github.com/vial-kb/vial-qmk) (GPL-2.0 or later), of which only facts are used. The Razer table holds facts from [OpenRazer](https://github.com/openrazer/openrazer): product IDs, names, limits and message numbers.

The ASUS report formats, product IDs and Azoth layout are based on the GPL-3.0 [G-Helper peripheral implementation](https://github.com/seerge/g-helper/tree/main/app/Peripherals) by seerge and contributors, including the [Harpe Ace Mini](https://github.com/seerge/g-helper/blob/main/app/Peripherals/Mouse/Models/HarpeAceMini.cs), [Azoth](https://github.com/seerge/g-helper/blob/main/app/Peripherals/Keyboard/Models/Azoth.cs) and [internal Aura controller IDs](https://github.com/seerge/g-helper/blob/main/app/USB/AsusHid.cs).

`crates/hardware/fixtures` contains reduced official [driver](https://rog.asus.com/support/webapi/product/GetPDDrivers?website=global&model=GU604VI&cpu=GU604VI&osid=52&systemCode=rog) and [BIOS](https://rog.asus.com/support/webapi/product/GetPDBIOS?website=global&model=GU604VI&cpu=GU604VI&osid=52&systemCode=rog) responses and two recorded internal HID report descriptors. Accessory packet tests currently use synthetic inputs.
