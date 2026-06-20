# CepeaFetch installer (Windows PowerShell)
#
# One-liner:
#   irm https://raw.githubusercontent.com/clerio95/Cepea-Etanol-Fetch/main/install.ps1 | iex
#
# Downloads the latest cepea_fetch.exe release into %LOCALAPPDATA%\CepeaFetch
# and (optionally) registers a weekly Task Scheduler job for friday afternoons.

$ErrorActionPreference = 'Stop'

$Owner   = 'clerio95'
$Repo    = 'Cepea-Etanol-Fetch'
$InstallDir = Join-Path $env:LOCALAPPDATA 'CepeaFetch'
$ExePath = Join-Path $InstallDir 'cepea_fetch.exe'
$AssetUrl = "https://github.com/$Owner/$Repo/releases/latest/download/cepea_fetch.exe"

Write-Host "Installing CepeaFetch to $InstallDir ..."
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Invoke-WebRequest -Uri $AssetUrl -OutFile $ExePath
Write-Host "Downloaded $ExePath"

# First run creates config.toml next to the exe, then exits without fetching.
& $ExePath | Out-Host
Write-Host "Edit 'output_dir' in $InstallDir\config.toml before the first real run."

# Register the weekly scheduled task (friday 15:00). Re-runs are idempotent.
$answer = Read-Host "Register weekly Task Scheduler job (friday 15:00)? [y/N]"
if ($answer -match '^[Yy]') {
    $action  = New-ScheduledTaskAction -Execute $ExePath -WorkingDirectory $InstallDir
    $trigger = New-ScheduledTaskTrigger -Weekly -DaysOfWeek Friday -At 15:00
    Register-ScheduledTask -TaskName 'CepeaFetch' -Action $action -Trigger $trigger -Force | Out-Null
    Write-Host "Scheduled task 'CepeaFetch' registered."
}

Write-Host "Done."
