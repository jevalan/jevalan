$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dotenvPath = Join-Path $repoRoot '.env'
$targetDir = 'target/debug/tui-visual-lab-build'

if (Test-Path -LiteralPath $dotenvPath) {
    $entry = Get-Content -LiteralPath $dotenvPath | Where-Object { $_ -match '^\s*JEVALAN_VISUAL_LAB_TARGET_DIR\s*=' } | Select-Object -Last 1
    if ($entry -match '^\s*JEVALAN_VISUAL_LAB_TARGET_DIR\s*=(.*)$') {
        $value = $Matches[1].Trim()
        if ($value.Length -ge 2 -and (($value[0] -eq '"' -and $value[-1] -eq '"') -or ($value[0] -eq "'" -and $value[-1] -eq "'"))) {
            $value = $value.Substring(1, $value.Length - 2)
        }
        if ($value) { $targetDir = $value }
    }
}

$env:CARGO_TARGET_DIR = if ([IO.Path]::IsPathRooted($targetDir)) { $targetDir } else { Join-Path $repoRoot $targetDir }
Push-Location $repoRoot
try {
    & cargo run --manifest-path (Join-Path $repoRoot 'target/debug/tui-visual-lab/Cargo.toml')
    $result = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $result
