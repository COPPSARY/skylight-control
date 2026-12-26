# Windows

For Windows 11, and Windows 10 from version 2004, on 64-bit Intel and AMD processors.

## Install

1. Download [SkylightControlSetup.exe](https://github.com/COPPSARY/skylight-control/releases/latest/download/SkylightControlSetup.exe).
2. Compare its SHA-256 with the one in the [release](https://github.com/COPPSARY/skylight-control/releases/latest). In PowerShell:

   ```powershell
   Get-FileHash "$HOME\Downloads\SkylightControlSetup.exe" -Algorithm SHA256
   ```

3. Open it. The setup is not signed for Windows, so a blue window may warn you. If the SHA-256 is right, choose
   **More info**, then **Run anyway**. If it is not, delete the file.
4. Choose **Install**. It is installed for your account only and needs no administrator rights.

If you have Armourless, the setup replaces it and keeps your settings.

### Acer, Alienware, Dell, HP and Lenovo

The firmware of these laptops only listens to an administrator. The app itself never runs as one. If your laptop has
such firmware, the panel shows **Set up**. After one question from Windows, a small helper is installed as a service. It
knows a short, fixed list of requests, such as "Silent mode", checks each one, starts when the app needs it, and ends
after a minute without work. Without it, everything that Windows offers still works.

## Update

New versions show up in the panel under **Updates**. A click downloads the new version, checks its signature and
starts it. Running a newer setup does the same.

## Remove

Windows Settings, Apps, Installed apps, Skylight Control, Uninstall. Tick **Also remove my settings** if you want
that. If you set up the helper, Windows asks once more to remove it. What you set on the laptop itself, such as the charge limit or the graphics mode, stays. Set it the way you
want before you remove the app.

## Files

| Where | What |
|---|---|
| `%LOCALAPPDATA%\SkylightControl` | The program |
| `%ProgramFiles%\Skylight Control` | The helper, only if you set it up. Its service is called `SkylightControlHelper` |
| `%LOCALAPPDATA%\SkylightControl\data` | The last list of drivers, and backups of accessory profiles |
| `%APPDATA%\SkylightControl\settings.json` | Your settings. Delete it to start over |

## Problems

**A control is missing.** Your laptop does not report it. See [what works on which laptop](../COMPATIBILITY.md).

**M4 does nothing.** Open Details, Settings, and look under Keys. Laptop keys should say Ready. Ctrl+Shift+F12
opens the panel on any keyboard. If that is taken by another app, the same place says so.

**A setting changes back.** Another app controls the same thing. Close it, or leave that setting to it.

**The graphics card stays on in Eco.** An app is still using it. Close games and editors, then try again.

If none of this helps, [report it](https://github.com/COPPSARY/skylight-control/issues/new/choose) with the code of your model.
