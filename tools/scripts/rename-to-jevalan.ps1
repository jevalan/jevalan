#Requires -Version 7.2
<#
.SYNOPSIS
    Renombra el proyecto de `jevalon` a `jevalan` en todas sus sedes: el repo, los proyectos
    hermanos y las configuraciones de hooks que viven fuera del repo.

.DESCRIPTION
    Sustitución literal de tres formas — `jevalon`, `Jevalon`, `JEVALON` — y nada más.

    NO toca `jev` a secas: `jev-hub/0.1`, el namespace `local.jev`, «nodos Jev» y `jev lab`
    se quedan como están. `jev` es el tallo real del proyecto, no parte del nombre público,
    y un `s/jev/jevalan/` lo destrozaría.

    Respeta codificación (BOM y no-BOM) y finales de línea: lee y escribe bytes, nunca
    `Get-Content`/`Set-Content`. Los dos nombres miden 7 caracteres, así que ninguna
    sustitución desplaza offsets ni números de línea.

    Los directorios se renombran con `Rename-Item`, no con `git mv`: hay varias raíces y no
    todas son un repo, y git detecta los renombrados igual al commitear (`git add -A`).

    Sin `-Apply` sólo simula y cuenta. Nada se escribe.

.PARAMETER Apply
    Escribe los cambios. Sin este conmutador, simulación.

.PARAMETER AllowDirty
    Permite ejecutar con cambios sin commitear. Por defecto se niega: este rename tiene que
    ir en su propio commit, o el diff mezcla ~1.800 sustituciones con el trabajo en vuelo
    (la migración a manifest v2, AGENTS.md §8).

.PARAMETER RaicesAdicionales
    Otras raíces a renombrar, además del repo. Cada una se recorre igual.

.PARAMETER FicherosExternos
    Ficheros sueltos fuera de toda raíz: configuraciones de hooks, perfiles, etc.

.PARAMETER ExtraExclude
    Rutas (relativas a su raíz, separador `/`) que no se deben tocar.

.EXAMPLE
    pwsh tools/scripts/rename-to-jevalan.ps1
    Enseña qué haría, sin escribir nada.

.EXAMPLE
    pwsh tools/scripts/rename-to-jevalan.ps1 -Apply `
      -RaicesAdicionales 'E:\workspace\personal\jev' `
      -FicherosExternos "$env:USERPROFILE\.claude\settings.json",
                        "$env:USERPROFILE\.config\crush\crushrc",
                        "$env:USERPROFILE\.dsh\profiles\desktop\package.json",
                        "$env:USERPROFILE\.dsh\profiles\desktop\pnpm-lock.yaml"
    El rename completo, incluidas las sedes de fuera del repo.
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [switch]$AllowDirty,
    [string[]]$RaicesAdicionales = @(),
    [string[]]$FicherosExternos = @(),
    [string[]]$ExtraExclude = @()
)

$ErrorActionPreference = 'Stop'

$RaizPrincipal = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Raices = @($RaizPrincipal) + $RaicesAdicionales

# Rutas que NO se tocan, relativas a su raíz. `.git` y `target` ni se miran (el segundo son
# gigas). Los demás son registros históricos: reescribirlos falsificaría el pasado. El más
# claro es el plan Go, cuyas rutas de import `github.com/jevalon/jevalon` describen un árbol
# que se eliminó el 2026-10-11 y que nunca se llamó de otra forma.
$Excluidos = @(
    '.git'
    'target'
    'node_modules'
    '.superpowers'
    # Artefactos del andamiaje de sesión y cachés de compilación (véase .gitignore).
    '.dsh-cargo-target'
    '.dsh-acl-recovery'
    'runs'
    '.vscode'
    '.idea'
    'docs/legacy-go-local-development.md'
    'docs/idea.md'
    'docs/superpowers/plans/2026-05-10-jevalon.md'
    'docs/superpowers/specs/2026-05-10-jevalon-design.md'
    'docs/superpowers/plans/2026-05-11-tui-architecture.md'
    'remove-go.ps1'
    # Artefactos de esta transición: hablan de los dos nombres a propósito, así que una
    # sustitución ciega los dejaría sin sentido. Se borran cuando el rename aterrice.
    'tools/scripts/rename-to-jevalan.ps1'
    'docs/rename-to-jevalan.md'
) + $ExtraExclude

# Nunca se reescribe un registro de sucesos pasados: diría que los eventos vinieron de un
# plugin que entonces no existía. `decisiones.jsonl` es el registro del plugin de DSH.
$ExcluidosPorNombre = @('decisiones.jsonl')

# Componentes que se ignoran en cualquier nivel, no sólo en la raíz: un `target` anidado es
# un caché de compilación, un `node_modules` anidado son dependencias y un `.venv` es un
# entorno de Python. Sin esto el recorrido se arrastra por gigas que no interesan.
$ComponentesIgnorados = @(
    '.git', 'target', 'node_modules',
    '.dsh-cargo-target', '.dsh-acl-recovery',
    '.venv', 'venv', '__pycache__', '.mypy_cache', '.pytest_cache', '.ruff_cache', '.tox', '.cache'
)

function Test-Excluido {
    param([string]$Rel)
    if ($ExcluidosPorNombre -contains [IO.Path]::GetFileName($Rel)) { return $true }
    # Los registros de sucesos no se reescriben nunca: un `.log` o un `.jsonl` con los nombres
    # nuevos afirmaría que esos sucesos ocurrieron después del rename.
    if (@('.log', '.jsonl') -contains [IO.Path]::GetExtension($Rel)) { return $true }
    foreach ($c in ($Rel -split '/')) {
        if ($ComponentesIgnorados -contains $c) { return $true }
    }
    foreach ($e in $Excluidos) {
        if ($Rel -eq $e -or $Rel.StartsWith("$e/")) { return $true }
    }
    return $false
}

# Se salta un directorio si es un caché de compilación (CACHEDIR.TAG, lo escribe cargo) o si
# es un enlace/junction. Los enlaces hay que saltarlos siempre: `.dsh-cargo-target` apunta a
# G:\dev\targets, y seguir un enlace que sube por el árbol es un bucle infinito.
function Test-Salto {
    param([string]$Dir, $Item)
    if ($Item.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $true }
    if (-not $Dir) { return $false }
    Test-Path -LiteralPath (Join-Path $Dir 'CACHEDIR.TAG')
}

function Get-Hijos {
    param([string]$Dir, [string]$Raiz)
    foreach ($item in Get-ChildItem -LiteralPath $Dir -Force) {
        $rel = [IO.Path]::GetRelativePath($Raiz, $item.FullName).Replace('\', '/')
        if (Test-Excluido $rel) { continue }
        if ($item.PSIsContainer) {
            if (Test-Salto $item.FullName $item) { continue }
            Get-Hijos $item.FullName $Raiz
        }
        elseif (-not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { $item }
    }
}

function Get-Directorios {
    param([string]$Dir, [string]$Raiz)
    foreach ($item in Get-ChildItem -LiteralPath $Dir -Force) {
        if (-not $item.PSIsContainer) { continue }
        $rel = [IO.Path]::GetRelativePath($Raiz, $item.FullName).Replace('\', '/')
        if (Test-Excluido $rel) { continue }
        if (Test-Salto $item.FullName $item) { continue }
        $item
        Get-Directorios $item.FullName $Raiz
    }
}

# Lee un fichero de texto preservando su BOM, o $null si es binario. Los finales de línea no
# se tocan porque nunca se parte el texto en líneas.
function Read-Texto {
    param([string]$Ruta)
    # Un fichero de texto con el nombre del proyecto dentro no llega a 8 MB. El tope evita
    # leer entero un binario grande —pesos de modelo, cintas de registro— sólo para descubrir
    # que tiene bytes nulos.
    $tamano = (Get-Item -LiteralPath $Ruta).Length
    if ($tamano -gt 8MB) {
        Write-Warning ("Se salta por tamaño ({0:N1} MB): {1}" -f ($tamano / 1MB), $Ruta)
        return $null
    }
    $bytes = [IO.File]::ReadAllBytes($Ruta)
    if ([Array]::IndexOf($bytes, [byte]0) -ge 0) { return $null }
    $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
    $texto = [Text.Encoding]::UTF8.GetString($bytes)
    if ($texto.StartsWith([char]0xFEFF)) { $texto = $texto.Substring(1) }
    [pscustomobject]@{ Texto = $texto; Bom = $bom }
}

function Write-Texto {
    param([string]$Ruta, [string]$Texto, [bool]$Bom)
    $utf8 = [Text.UTF8Encoding]::new($false)
    $nuevos = $utf8.GetBytes($Texto)
    if ($Bom) {
        $conBom = [byte[]]::new($nuevos.Length + 3)
        $conBom[0] = 0xEF; $conBom[1] = 0xBB; $conBom[2] = 0xBF
        [Array]::Copy($nuevos, 0, $conBom, 3, $nuevos.Length)
        $nuevos = $conBom
    }
    [IO.File]::WriteAllBytes($Ruta, $nuevos)
}

# Case-sensitive a propósito: así `jevalon` no toca `Jevalon` ni `JEVALON`.
function Convertir-Texto {
    param([string]$Texto)
    $Texto.Replace('jevalon', 'jevalan').Replace('Jevalon', 'Jevalan').Replace('JEVALON', 'JEVALAN')
}

# --- Preflight -------------------------------------------------------------------------

if (-not (Test-Path (Join-Path $RaizPrincipal 'Cargo.toml'))) {
    throw "$RaizPrincipal no parece la raíz del repo: falta Cargo.toml"
}

$git = Get-Command git -ErrorAction SilentlyContinue
foreach ($raiz in $Raices) {
    if (-not (Test-Path -LiteralPath $raiz)) { throw "No existe la raíz $raiz" }
    if (-not $git) { continue }
    if (-not (Test-Path (Join-Path $raiz '.git'))) { continue }   # subproyectos: no se comprueban
    # Sólo se queja de lo ya seguido: el script y el runbook pueden estar sin commitear sin
    # que eso ensucie el diff del rename.
    $sucio = & git -C $raiz status --porcelain --untracked-files=no
    if ($sucio -and -not $AllowDirty) {
        throw @"
Hay cambios sin commitear en ficheros ya seguidos de $raiz ($($sucio.Count) entradas).
Commitea o guarda antes de renombrar: este cambio tiene que ser un commit propio.
Si de verdad quieres seguir: -AllowDirty
"@
    }
}

# --- Qué se va a renombrar -------------------------------------------------------------

$contenido = @()     # ficheros de texto con sustituciones, dentro de alguna raíz
$externos = @()      # ficheros sueltos fuera de toda raíz (hooks, perfiles)
$dirs = @()          # directorios cuyo nombre lleva el nombre del proyecto

foreach ($raiz in $Raices) {
    foreach ($f in Get-Hijos $raiz $raiz) {
        $leido = Read-Texto $f.FullName
        if (-not $leido) { continue }
        $n = ([regex]::Matches($leido.Texto, 'jevalon|Jevalon|JEVALON')).Count
        if ($n -gt 0) { $contenido += [pscustomobject]@{ Fichero = $f; Texto = $leido.Texto; Bom = $leido.Bom; N = $n; Raiz = $raiz } }
    }
    $dirs += @(Get-Directorios $raiz $raiz | Where-Object { $_.Name -like '*jevalon*' })
}

foreach ($ruta in $FicherosExternos) {
    if (-not (Test-Path -LiteralPath $ruta)) { Write-Warning "No existe (se salta): $ruta"; continue }
    $leido = Read-Texto $ruta
    if (-not $leido) { Write-Warning "Parece binario (se salta): $ruta"; continue }
    $n = ([regex]::Matches($leido.Texto, 'jevalon|Jevalon|JEVALON')).Count
    if ($n -gt 0) { $externos += [pscustomobject]@{ Fichero = (Get-Item -LiteralPath $ruta); Texto = $leido.Texto; Bom = $leido.Bom; N = $n } }
}

$total = ($contenido.N | Measure-Object -Sum).Sum + ($externos.N | Measure-Object -Sum).Sum
if (-not $total) { $total = 0 }

function Show-Grupo {
    param([string]$Titulo, $Items)
    Write-Host ''
    Write-Host "$Titulo ($($Items.Count))" -ForegroundColor Cyan
    $Items | Sort-Object -Property N -Descending | Select-Object -First 15 |
        ForEach-Object { Write-Host ("  {0,5}  {1}" -f $_.N, $_.Fichero.FullName) }
    if ($Items.Count -gt 15) { Write-Host "  ... y $($Items.Count - 15) más" }
}

Write-Host ''
Write-Host "Raíces: $($Raices -join ' | ')"
Show-Grupo 'Directorios a renombrar' @($dirs | ForEach-Object { [pscustomobject]@{ N = 0; Fichero = $_ } })
Show-Grupo 'Ficheros a reescribir (en las raíces)' $contenido
Show-Grupo 'Ficheros externos a reescribir' $externos
Write-Host ''
Write-Host "Sustituciones totales: $total"

if (-not $Apply) {
    Write-Host ''
    Write-Host 'Simulación: no se ha escrito nada. Repite con -Apply para hacerlo.' -ForegroundColor Yellow
    return
}

# --- Aplicar ---------------------------------------------------------------------------

# Primero el contenido y después los directorios; al revés no vale, porque los FileInfo ya
# capturados apuntarían a rutas que acaban de desaparecer.
foreach ($f in $contenido) {
    Write-Texto $f.Fichero.FullName (Convertir-Texto $f.Texto) $f.Bom
}
foreach ($f in $externos) {
    Write-Texto $f.Fichero.FullName (Convertir-Texto $f.Texto) $f.Bom
}
Write-Host "reescritos: $($contenido.Count + $externos.Count) ficheros ($total sustituciones)" -ForegroundColor Green

# Ficheros cuyo NOMBRE lleva el nombre del proyecto. El caso que obliga: las instantáneas de
# insta se llaman como la ruta del módulo del test (`jevalon_tui__screens__…snap`), así que si
# no se renombran, el test busca `jevalan_tui__…snap` y falla.
foreach ($raiz in $Raices) {
    foreach ($f in (Get-Hijos $raiz $raiz | Where-Object { $_.Name -like '*jevalon*' })) {
        $nuevo = Convertir-Texto $f.Name
        if ($nuevo -eq $f.Name) { continue }
        Rename-Item -LiteralPath $f.FullName -NewName $nuevo
        Write-Host "renombrado: $($f.FullName) -> $nuevo" -ForegroundColor Green
    }
}

# De más profundo a menos: así ningún padre renombrado invalida la ruta de un hijo pendiente.
foreach ($d in $dirs | Sort-Object { $_.FullName.Length } -Descending) {
    if (-not (Test-Path -LiteralPath $d.FullName)) { continue }   # ya se fue con su padre
    $nuevo = $d.Name -replace 'jevalon', 'jevalan'
    $destino = Join-Path $d.Parent.FullName $nuevo
    if (Test-Path -LiteralPath $destino) { throw "Ya existe $destino; revisa el estado antes de seguir." }
    Rename-Item -LiteralPath $d.FullName -NewName $nuevo
    Write-Host "renombrado: $($d.FullName) -> $nuevo" -ForegroundColor Green
}

# --- Siguiente -------------------------------------------------------------------------

Write-Host ''
Write-Host 'Siguiente:' -ForegroundColor Cyan
Write-Host '  1. Si hay perfiles con enlaces (el plugin de DSH), rehacer el enlace: pnpm install'
Write-Host '  2. $env:CARGO_TARGET_DIR = Join-Path $env:TEMP ''jevalan-target''   # AGENTS.md §2'
Write-Host '  3. cargo build --workspace'
Write-Host '  4. cargo test --workspace   # ya venía rojo (AGENTS.md §8): compara con el baseline'
Write-Host '  5. git add -A; git commit -m "Rename jevalon -> jevalan"   (en cada repo)'
Write-Host '  6. La máquina: docs/rename-to-jevalan.md, fases 2 y 2b'
Write-Host ''
