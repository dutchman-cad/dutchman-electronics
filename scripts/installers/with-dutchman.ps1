# Setup on a computer that has the published Dutchman and the last release of this module:
# the new module replaces the old one, and Dutchman reads a board with it. Dutchman stays
# installed, so the wizard pictures show its "Open Dutchman now".
param([Parameter(Mandatory)][string]$Installer, [Parameter(Mandatory)][string]$Version,
      [Parameter(Mandatory)][string]$Board, [Parameter(Mandatory)][string]$Scratch)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This installs Dutchman: only for a disposable build machine.' }
New-Item -ItemType Directory -Force $Scratch | Out-Null
$Scratch = (Resolve-Path $Scratch).Path
$report = Join-Path $Scratch 'with-dutchman.txt'

function Get-Release([string]$Repository, [string]$Pattern, [string]$Folder) {
    gh release download --repo $Repository --pattern $Pattern --pattern "$Pattern.sha256" --dir $Folder
    if ($LASTEXITCODE -ne 0) { throw "No $Pattern in the last release of $Repository" }
    $file = Get-ChildItem $Folder -Exclude '*.sha256' | Select-Object -First 1
    $expected = ((Get-Content "$($file.FullName).sha256" -Raw) -split '\s+')[0]
    if ((Get-FileHash $file.FullName -Algorithm SHA256).Hash -ne $expected) { throw "$($file.Name) has the wrong SHA256" }
    return $file
}
function Start-Checked([string]$Program, [string[]]$Arguments) {
    $process = Start-Process -FilePath $Program -ArgumentList $Arguments -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "$Program exited with $($process.ExitCode)" }
}

$msi = Get-Release 'dutchman-cad/dutchman' 'dutchman-[0-9]*-x86_64-pc-windows-msvc.msi' "$Scratch/dutchman"
Start-Checked 'msiexec.exe' @('/i', "`"$($msi.FullName)`"", '/qn', '/norestart')
$dutchman = "$env:LOCALAPPDATA\Programs\Dutchman"
if (!(Test-Path "$dutchman\dutchman.exe")) { throw "Dutchman is not in $dutchman" }

$zip = Get-Release 'dutchman-cad/dutchman-electronics' 'dutchman-electronics-*-x86_64-pc-windows-msvc.zip' "$Scratch/last"
Expand-Archive $zip.FullName "$Scratch/last-files"
$modules = "$env:LOCALAPPDATA\Dutchman\modules"
$module = "$modules\dutchman-electronics.exe"
if (Test-Path $module) { throw "$module is already there" }
New-Item -ItemType Directory -Force $modules | Out-Null
Copy-Item (Get-ChildItem "$Scratch/last-files" -Recurse -Filter 'dutchman-electronics.exe').FullName $module
$before = & $module --version

$app = "$Scratch\app"
Start-Checked $Installer @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', "/DIR=`"$app`"", "/LOG=`"$Scratch\over-last.log`"")
$after = & $module --version
if ($after -ne "dutchman-electronics $Version") { throw "after setup the module says '$after'" }

# Without the copy that Dutchman includes, only ours can answer.
$included = "$dutchman\dutchman-electronics.exe"
$aside = "$Scratch\included.exe"
if (Test-Path $included) { Move-Item $included $aside }
try {
    $layers = & "$dutchman\dutchman.exe" --yes layers $Board 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or $layers -notmatch 'F\.Cu') { throw "Dutchman did not read the board:`n$layers" }
} finally {
    if (Test-Path $aside) { Move-Item $aside $included }
}
& "$PSScriptRoot/uninstall.ps1" -Program "$app\unins000.exe" -Log "$Scratch\uninstall-over-last.log"
if (Test-Path $module) { throw 'uninstall left the module' }
Set-Content $report @("$($msi.BaseName): installed", "before setup: $before", "after setup: $after", '', $layers)
Get-Content $report
