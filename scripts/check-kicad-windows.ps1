$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$stock = Join-Path $env:ProgramFiles 'KiCad\10.0\share\kicad\3dmodels'
$board = 'crates/kicad-pcb/tests/boards/k10-windows-stock.kicad_pcb'
$models = @{
    R1 = 'Resistor_SMD.3dshapes\R_0603_1608Metric.step'
    C1 = 'Capacitor_SMD.3dshapes\C_0603_1608Metric.step'
    J1 = 'Connector_JST.3dshapes\JST_XH_B2B-XH-A_1x02_P2.50mm_Vertical.step'
}
# We isolate config so runner state cannot supply a model path accidentally.
$env:APPDATA = Join-Path $env:RUNNER_TEMP 'dutchman-kicad-appdata'
$config = Join-Path $env:APPDATA 'kicad\10.0\kicad_common.json'
New-Item -ItemType Directory -Force (Split-Path $config) | Out-Null
Remove-Item Env:KICAD10_3DMODEL_DIR -ErrorAction SilentlyContinue
Remove-Item Env:DUTCHMAN_ELECTRONICS_KICAD -ErrorAction SilentlyContinue

function Check-Package($name, $expectedRoot) {
    $out = "windows-library-results/$name"
    & ./target/debug/dutchman-electronics.exe read $board --out $out --json --no-downloads | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Read failed: $name" }
    $manifest = Get-Content "$out/manifest.json" -Raw | ConvertFrom-Json
    if (@($manifest.missing_models).Count -ne 0) { throw "$name has missing models" }
    foreach ($ref in $models.Keys) {
        $parts = @($manifest.parts | Where-Object name -EQ $ref)
        if ($parts.Count -ne 1) { throw "$name must contain exactly one $ref" }
        $part = $parts[0]
        # We label direct variable-expanded paths 'file', including paths into KiCad.
        # Byte comparison proves the model came from the expected library, without a fallback body.
        if ($part.model_source -ne 'file') { throw "$name/$ref has unexpected model_source: $($part.model_source)" }
        $entries = @($manifest.models | Where-Object id -EQ $part.model)
        if ($entries.Count -ne 1) { throw "$name/$ref has no unique model file" }
        $actual = (Get-FileHash (Join-Path $out $entries[0].file) -Algorithm SHA256).Hash
        $expected = (Get-FileHash (Join-Path $expectedRoot $models[$ref]) -Algorithm SHA256).Hash
        if ($actual -ne $expected) { throw "$name/$ref used the wrong model bytes" }
    }
    Write-Host "Verified $name`: all three stock-linked parts resolved; no missing models."
}

'{}' | Set-Content $config
Check-Package 'installed-library' $stock

# We distinguish each override from stock with harmless trailing STEP whitespace.
function Copy-TestLibrary($name, $suffix) {
    $root = Join-Path $env:RUNNER_TEMP $name
    foreach ($relative in $models.Values) {
        $dest = Join-Path $root $relative
        New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
        Copy-Item (Join-Path $stock $relative) $dest -Force
        [System.IO.File]::AppendAllText($dest, $suffix)
    }
    return $root
}
$custom = Copy-TestLibrary 'kicad-config-models' "`n"
@{environment = @{vars = @{KICAD10_3DMODEL_DIR = $custom}}} | ConvertTo-Json -Depth 4 | Set-Content $config
Check-Package 'appdata-config' $custom
$env:KICAD10_3DMODEL_DIR = Copy-TestLibrary 'kicad-environment-models' "`n`n"
Check-Package 'environment-over-config' $env:KICAD10_3DMODEL_DIR
