# HotWing installer for Windows.
# Run in PowerShell:  irm https://raw.githubusercontent.com/mihaelrodek/HotWing/main/install.ps1 | iex
# Downloads the latest release into %LOCALAPPDATA%\HotWing, adds Start menu and desktop
# shortcuts and starts the program. Needs no administrator rights. Run it again to update.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { 'arm64' } else { 'x64' }
$url = "https://github.com/mihaelrodek/HotWing/releases/latest/download/hotwing-windows-$arch.zip"
$dir = if ($env:HOTWING_INSTALL_DIR) { $env:HOTWING_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'HotWing' }
$zip = Join-Path ([IO.Path]::GetTempPath()) "hotwing-$arch.zip"
$exe = Join-Path $dir 'hotwing.exe'

Write-Host "Downloading HotWing ($arch)..."
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing

# an open HotWing would keep hotwing.exe locked
Get-Process hotwing -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Expand-Archive -Path $zip -DestinationPath $dir -Force
Remove-Item $zip -Force
if (-not (Test-Path $exe)) { throw "hotwing.exe was not found in the download." }
Unblock-File -Path $exe

$shell = New-Object -ComObject WScript.Shell
foreach ($folder in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) {
    $link = $shell.CreateShortcut((Join-Path $folder 'HotWing.lnk'))
    $link.TargetPath = $exe
    $link.WorkingDirectory = $dir
    $link.Description = 'HotWing - wing designer for hot-wire CNC foam cutters'
    $link.Save()
}

Write-Host "HotWing is installed in $dir"
Write-Host "Start it from the Start menu or the desktop shortcut."
if (-not $env:HOTWING_NO_LAUNCH) { Start-Process -FilePath $exe -WorkingDirectory $dir }
