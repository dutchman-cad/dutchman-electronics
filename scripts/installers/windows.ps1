param([Parameter(Mandatory)][string]$Version,
      [Parameter(Mandatory)][string]$Archive,
      [Parameter(Mandatory)][string]$Artwork,
      [Parameter(Mandatory)][string]$Work,
      [Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
$compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (!(Test-Path $compiler)) { throw 'The runner must provide Inno Setup 6; no unpinned download is allowed.' }
& $compiler /? | Select-Object -First 3
# Install exactly the files of the finished archive.
Expand-Archive -Path $Archive -DestinationPath $Work -Force
$source = (Resolve-Path (Join-Path $Work ([IO.Path]::GetFileNameWithoutExtension($Archive)))).Path
$bytes = (Get-ChildItem -File $source | Where-Object { $_.Name -notin 'README.md', 'INSTALL.md' } |
    Measure-Object -Property Length -Sum).Sum
New-Item -ItemType Directory -Force $Output | Out-Null
$numeric = ($Version -split '[-+]')[0]
# The uninstaller adds a few megabytes to the installed size.
& $compiler "/DVersion=$Version" "/DNumericVersion=$numeric" "/DSource=$source" `
    "/DArtwork=$((Resolve-Path $Artwork).Path)" "/DOutput=$((Resolve-Path $Output).Path)" `
    "/DInstalledKiB=$([int][Math]::Ceiling($bytes / 1024) + 4096)" `
    "$PSScriptRoot/windows.iss"
if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed.' }
