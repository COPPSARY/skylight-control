# User guide

What you see depends on your computer. If it cannot do something, the panel does not show it. Where the maker's own
fan modes cannot be reached yet, the modes are the power modes of Windows.

## The panel

M4 opens and closes it. So do a click on the tray icon and Ctrl+Shift+F12 from any keyboard. The top shows
temperatures, fan speed and where the power comes from.

| Row | What it does |
|---|---|
| Mode | Silent, Balanced or Turbo. Battery and charger each keep their own |
| Graphics | **Eco** turns the graphics card off. **Standard** uses it when needed. **Ultimate** connects the display straight to it, after a restart |
| Screen | The refresh rates your display reports, and overdrive |
| Charge limit | Stops charging at 60, 80 or 100% |
| Keyboard | Brightness. A click on the colour opens the effects |

You can drag the buttons in a row, as well as click them.

Below the rows are the batteries of your mouse, keyboard, headset and everything else that tells how full it is. A
click on one opens its page. Without any, the row is not there.

**When something connects,** a short message shows its name and battery. Click it to open the page of that device.
You can turn these messages off under Details, Settings. With Skylight they appear on its island. Skylight already
tells of Bluetooth devices by itself, so those are not told twice.

> [!IMPORTANT]
> Save your work before you change the graphics mode. Eco can close apps that use the graphics card, and
> displays connected through it go blank. The panel asks every time.

## Details

The sliders at the top of the panel open it, beside the panel.

| Part | What is there |
|---|---|
| Tuning | Processor boost, a limit for sustained power, and the fan curves |
| System | What happens when you plug in or unplug, and the services of your laptop's maker |
| Info | Model, battery health, sensors, display modes |
| Settings | Glass to black, start with Windows, messages when something connects, Skylight, and the state of the keys |

**Processor boost.** Off keeps the processor at its base speed. The laptop gets cooler and quieter, and heavy work
takes longer.

**Fan curves.** Pick both fans or one, and drag the eight points. The shaded part is what the firmware wants at
least. A curve belongs to the mode you are in. **Apply** uses it, **Reset** goes back to the one from the factory.

**Power limit.** 45, 35 or 25 W for long heavy work. It only ever lowers what the laptop allows by itself.

**Services.** Each one says what stops working without it. You can start it again in the same place.

## Keys

| Key | What it does |
|---|---|
| M4 | Shows or hides the panel |
| M3 | Turns the microphone on or off |
| Fn+F5 | Balanced, Turbo, Silent |
| Fn+F4 | Next effect of the keyboard light |
| Ctrl+Shift+F12 | The panel, from any keyboard |
| Ctrl+Shift+F5 | Next fan mode, from any keyboard |

If a key does two things at once, another app answers it too. On ASUS laptops, open Details, System, and choose
**Use this app** next to Laptop keys and popups. That stops the ASUS Optimization service. Some other shortcuts,
such as the one for the touchpad, may stop working. You can switch back there.

## Commands

The installed program also takes commands, for scripts and other apps:

```
skylight-control show                 opens the panel
skylight-control set mode silent      silent, balanced or turbo
skylight-control set gpu eco          eco, standard or ultimate, asks in the panel first
skylight-control status               everything it knows, as JSON
```
