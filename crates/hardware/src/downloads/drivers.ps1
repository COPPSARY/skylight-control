# Compiled into the app. Windows Update Agent selects applicable drivers.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$missing = @(Get-CimInstance -Query 'SELECT Name, HardwareID, CompatibleID FROM Win32_PnPEntity WHERE Present = TRUE AND ConfigManagerErrorCode = 28')
if (!$missing.Count) { if ($install) {exit 10}; '[]'; exit 0 }
$session = New-Object -ComObject Microsoft.Update.Session
$session.ClientApplicationID = 'Skylight Control'
$searcher = $session.CreateUpdateSearcher()
$search = $searcher.Search("IsInstalled=0 and IsHidden=0 and Type='Driver'")
if ($search.ResultCode -ne 2) { exit 11 }
$found = @()
foreach ($update in $search.Updates) {
    $hardware = $update.DriverHardwareID
    if (!$hardware -or $update.IsBeta -or $update.InstallationBehavior.CanRequestUserInput) { continue }
    $targets = @($missing | Where-Object { ($_.HardwareID -contains $hardware) -or ($_.CompatibleID -contains $hardware) })
    if (!$targets.Count) { continue }
    $identity = $update.Identity
    if (!$install) {
        $found += [ordered]@{
            id = $identity.UpdateID
            revision = $identity.RevisionNumber
            title = $update.Title
            hardware = $hardware
            size = $update.MaxDownloadSize
            licensed = $update.EulaAccepted
        }
        continue
    }
    if ($identity.UpdateID -ne $wanted -or $identity.RevisionNumber -ne $revision) { continue }
    if (!$update.EulaAccepted) { exit 12 }
    $selection = New-Object -ComObject Microsoft.Update.UpdateColl
    [void]$selection.Add($update)
    $downloader = $session.CreateUpdateDownloader()
    $downloader.Updates = $selection
    $download = $downloader.Download()
    if ($download.GetUpdateResult(0).ResultCode -ne 2 -or !$update.IsDownloaded) {exit 13}
    $installer = $session.CreateUpdateInstaller()
    if ($installer.RebootRequiredBeforeInstallation) {exit 14}
    $stillMissing = @(Get-CimInstance -Query 'SELECT HardwareID, CompatibleID FROM Win32_PnPEntity WHERE Present = TRUE AND ConfigManagerErrorCode = 28' |
        Where-Object { ($_.HardwareID -contains $hardware) -or ($_.CompatibleID -contains $hardware) })
    if (!$stillMissing.Count) {exit 10}
    $installer.Updates = $selection
    $installer.AllowSourcePrompts = $false
    $installed = $installer.Install()
    if ($installed.GetUpdateResult(0).ResultCode -ne 2) {exit 15}
    if ($installed.RebootRequired) {exit 16}
    exit 0
}
if ($install) {exit 10}
ConvertTo-Json -InputObject $found -Compress
