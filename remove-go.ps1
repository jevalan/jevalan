# remove-go.ps1
# Retira el arbol Go y la basura de sesion del repo jevalon.
#
# Uso:  cd E:\workspace\personal\jevalon
#       pwsh -File .\remove-go.ps1
#
# ASCII a proposito: evita problemas de codificacion al pasar por
# Windows PowerShell 5.1.
#
# NO toca: src/crates/, src/sdk-ts/, config/schema/, config/flows/, capabilities*/, config/lab/, docs/,
#          .env, ni ningun progress.md / plan-path de .superpowers/sdd.
#
# Si `cargo test` YA falla antes de borrar, el motivo es ajeno a este script
# (C: lleno, o el trabajo v2 sin commitear). Por eso se comparan los
# resultados de antes y despues: si coinciden, el borrado no cambio nada.

Set-Location 'E:\workspace\personal\jevalon'
$ErrorActionPreference = 'Stop'

$expected = 'E:\workspace\personal\jevalon'
$root = (Get-Location).Path
if ($root -ne $expected) { throw "Directorio inesperado: $root" }
if (-not (Test-Path '.\Cargo.toml')) { throw 'No encuentro Cargo.toml: no es la raiz del repo' }

$goTargets = @('cmd', 'internal', 'web', 'go.mod', 'go.sum', 'config.mock.yaml')
$sdd = '.superpowers\sdd'
$junk = @(
    "$sdd\2026-10-10-hub-profile-and-manifest-v2\capabilities-copy.exe",
    "$sdd\2026-10-10-hub-profile-and-manifest-v2\sonda.exe",
    "$sdd\2026-10-10-hub-profile-and-manifest-v2\sonda.pdb",
    "$sdd\2026-10-10-hub-profile-and-manifest-v2\tmp-env.txt",
    "$sdd\2026-10-10-flow-editor-workbench\task-1-tests.log"
)
# sonda.rs es codigo fuente, no un artefacto: es la sonda minima con la que se
# aislo el fallo de "Acceso denegado". Ponlo en $true si no la quieres guardar.
$borrarSonda = $false
if ($borrarSonda) { $junk += "$sdd\2026-10-10-hub-profile-and-manifest-v2\sonda.rs" }

function Remove-Verified([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path)
    if (-not $full.StartsWith("$expected\")) { throw "Ruta fuera del repo: $full" }
    if (Test-Path -LiteralPath $full) {
        Write-Host "    - $full"
        Remove-Item -LiteralPath $full -Recurse -Force
    } else {
        Write-Host "    (ya no existe) $full"
    }
}

Write-Host "`n=== 0. Espacio en C: ===" -ForegroundColor Cyan
Get-PSDrive C | Select-Object Name, @{n='LibreGiB';e={'{0:N2}' -f ($_.Free / 1GB)}}

Write-Host "`n=== 1. Control de versiones ===" -ForegroundColor Cyan
$ErrorActionPreference = 'Continue'
$gitRoot = git rev-parse --show-toplevel 2>$null
$inGit = ($LASTEXITCODE -eq 0 -and $gitRoot)
$ErrorActionPreference = 'Stop'
if ($inGit) {
    Write-Host "    Repo git: $gitRoot"
    Write-Host "    git status --short (el trabajo v2 sin commitear debe seguir ahi):"
    git status --short
} else {
    Write-Host "    SIN repositorio git -> el borrado seria IRREVERSIBLE." -ForegroundColor Yellow
}

Write-Host "`n=== 2. Poda previa (regenerable) ===" -ForegroundColor Cyan
Remove-Verified 'web\node_modules'
Remove-Verified "$sdd\2026-10-10-hub-profile-and-manifest-v2\target"

Write-Host "`n=== 3. Copia de seguridad del arbol Go ===" -ForegroundColor Cyan
$backup = 'E:\workspace\personal\jevalon-go-backup'
if ($inGit) {
    Write-Host "    No hace falta: hay git, el borrado es recuperable."
} else {
    if (Test-Path $backup) { throw "Ya existe $backup; revisalo antes de continuar" }
    New-Item -ItemType Directory -Path $backup | Out-Null
    foreach ($t in $goTargets) {
        if (Test-Path -LiteralPath $t) {
            Copy-Item -LiteralPath $t -Destination $backup -Recurse -Force
        }
    }
    Write-Host ("    Copiados {0} ficheros a {1}" -f (Get-ChildItem $backup -Recurse -File).Count, $backup)
}

Write-Host "`n=== 4. Baseline de tests ANTES de borrar ===" -ForegroundColor Cyan
Write-Host "    Puede tardar varios minutos."
$ErrorActionPreference = 'Continue'
cargo test --workspace 2>&1 |
    Tee-Object -FilePath "$env:TEMP\jevalon-antes.txt" |
    Select-String 'test result:'
$antesCode = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
Select-String -Path "$env:TEMP\jevalon-antes.txt" -Pattern 'test result:' |
    ForEach-Object Line | Set-Content "$env:TEMP\jevalon-antes-resumen.txt"
Write-Host "    exit code del baseline: $antesCode"

Write-Host "`n=== 5. Borrado: arbol Go ===" -ForegroundColor Cyan
foreach ($t in $goTargets) { Remove-Verified $t }

Write-Host "`n=== 6. Borrado: basura de sesion ===" -ForegroundColor Cyan
foreach ($j in $junk) { Remove-Verified $j }

Write-Host "`n=== 7. Verificacion ===" -ForegroundColor Cyan
Write-Host "    Queda algo de Go?"
$goLeft = Get-ChildItem -Path . -Recurse -File -ErrorAction SilentlyContinue | Where-Object {
    $_.FullName -notmatch '\\target\\' -and $_.FullName -notmatch '\\node_modules\\' -and
    ($_.Name -eq 'go.mod' -or $_.Name -eq 'go.sum' -or $_.Extension -eq '.go')
}
if ($goLeft) { $goLeft.FullName } else { Write-Host "    Nada. Limpio." }

Write-Host "`n    Build Rust:"
$ErrorActionPreference = 'Continue'
cargo build --workspace
Write-Host "`n    Tests Rust (despues):"
cargo test --workspace 2>&1 |
    Tee-Object -FilePath "$env:TEMP\jevalon-despues.txt" |
    Select-String 'test result:'
$despuesCode = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
Select-String -Path "$env:TEMP\jevalon-despues.txt" -Pattern 'test result:' |
    ForEach-Object Line | Set-Content "$env:TEMP\jevalon-despues-resumen.txt"
Write-Host "    exit code despues: $despuesCode"

Write-Host "`n=== 8. Comparacion antes/despues ===" -ForegroundColor Cyan
$antes = @(Get-Content "$env:TEMP\jevalon-antes-resumen.txt" -ErrorAction SilentlyContinue)
$despues = @(Get-Content "$env:TEMP\jevalon-despues-resumen.txt" -ErrorAction SilentlyContinue)
if ($antes.Count -eq 0 -or $despues.Count -eq 0) {
    Write-Host "    Baseline no disponible (los tests no llegaron a correr)." -ForegroundColor Yellow
    Write-Host "    Arregla el disco/compilacion y repite para tener una comparacion real."
} else {
    $diff = Compare-Object $antes $despues
    if ($diff) {
        Write-Host "    HAY DIFERENCIAS:" -ForegroundColor Yellow
        $diff
    } else {
        Write-Host "    Identicos: el borrado de Go no cambio nada." -ForegroundColor Green
    }
}

Write-Host "`n=== Hecho ===" -ForegroundColor Cyan
if ($inGit) { Write-Host "    Revisa 'git status' y commitea cuando quieras." }
Write-Host "    Borra este script cuando ya no lo necesites: .\remove-go.ps1"
