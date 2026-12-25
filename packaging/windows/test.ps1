# Installs the last version called Armourless, updates it with the new setup, and
# removes it again. For a computer that is thrown away afterwards, such as a runner.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This replaces the installed version. Run it only on a build server.' }
$old = "$env:LOCALAPPDATA\Armourless"; $new = "$env:LOCALAPPDATA\SkylightControl"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$apps = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$menu = [Environment]::GetFolderPath('Programs'); $desk = [Environment]::GetFolderPath('Desktop')
function Test-That([string]$What, [bool]$Ok) { if ($Ok) { "ok    $What" } else { throw "WRONG $What" } }
function Start-Quiet([string]$File, [string[]]$With) {
    $p = Start-Process $File $With -PassThru
    if (-not $p.WaitForExit(90000)) { throw "$File did not end" }
    if ($p.ExitCode) { throw "$File ended with $($p.ExitCode)" }
}
function Get-Run([string]$Name) { (Get-ItemProperty $run).$Name }
function Wait-For([scriptblock]$What) { foreach ($i in 1..60) { if (& $What) { return $true }; Start-Sleep -Milliseconds 500 }; $false }

$first = "$env:TEMP\old-setup.exe"
Invoke-WebRequest 'https://github.com/COPPSARY/skylight-control/releases/download/v0.1.2/Armourless_0.1.2_x64-setup.exe' -OutFile $first
if ((Get-FileHash $first).Hash -ne '8240507e79435563980708c8c4f7239125712c00f43a9f3d3f53ee3fe05c0f57') { throw 'Not the setup that was published.' }
Start-Quiet $first '/S'
Test-That 'the old version is there' (Test-Path "$old\armourless.exe")
New-Item -ItemType Directory -Force "$env:APPDATA\Armourless" | Out-Null
Set-Content "$env:APPDATA\Armourless\settings.json" '{"chargeLimit":80,"black":0.25}'
Start-Process "$old\armourless.exe"
Test-That 'the old version runs' (Wait-For { Get-Process armourless -ErrorAction SilentlyContinue })
Start-Sleep 3

# Just as the old version starts it.
Start-Quiet $Setup '/S', '/R', '/UPDATE', '/ARGS'
Test-That 'the old version ended' (-not (Get-Process armourless -ErrorAction SilentlyContinue))
Test-That 'the old folder is gone' (-not (Test-Path $old))
Test-That 'the old entries are gone' (-not (Test-Path "$apps\Armourless") -and -not (Get-Run Armourless))
Test-That 'no old shortcut is left' (-not (Test-Path "$menu\Armourless.lnk") -and -not (Test-Path "$desk\Armourless.lnk"))
Test-That 'the new shortcut is there' (Test-Path "$menu\Skylight Control.lnk")
Test-That 'it still opens at sign-in' ((Get-Run SkylightControl) -eq "`"$new\skylight-control.exe`"")
Test-That 'the new version runs' (Wait-For { Get-Process skylight-control -ErrorAction SilentlyContinue })
$settings = "$env:APPDATA\SkylightControl\settings.json"
Test-That 'the settings came along' ((Wait-For { Test-Path $settings }) -and (Get-Content $settings -Raw | ConvertFrom-Json).chargeLimit -eq 80)
Test-That 'the old settings are still there' (Test-Path "$env:APPDATA\Armourless\settings.json")
# With pipes instead of a console, as Skylight does.
$answer = {
    $start = [Diagnostics.ProcessStartInfo]::new("$new\skylight-control.exe", 'card')
    $start.RedirectStandardOutput = $true; $start.UseShellExecute = $false
    [Diagnostics.Process]::Start($start).StandardOutput.ReadToEnd()
}
Test-That 'it answers' (Wait-For { (& $answer) -match '"title"' })

# From one new version to the next, while it is open.
$before = (Get-Process skylight-control).Id
Start-Quiet $Setup '/S', '/UPDATE', '/R'
Test-That 'the update opened it again' (Wait-For { $p = Get-Process skylight-control -ErrorAction SilentlyContinue; $p -and $p.Id -ne $before })
Start-Sleep 2

Copy-Item "$new\uninstall.exe" "$env:TEMP\remove.exe"
Start-Quiet "$env:TEMP\remove.exe" '/S', "_?=$new"
Test-That 'it ended and is gone' (-not (Get-Process skylight-control -ErrorAction SilentlyContinue) -and -not (Test-Path "$new\skylight-control.exe"))
Test-That 'no entries are left' (-not (Test-Path "$apps\SkylightControl") -and -not (Get-Run SkylightControl) -and -not (Test-Path "$menu\Skylight Control.lnk"))
Test-That 'the settings stay' (Test-Path $settings)
