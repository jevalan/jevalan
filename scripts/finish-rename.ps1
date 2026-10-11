#Requires -Version 7.2
<#
.SYNOPSIS
    Acaba el rename en un solo paso: el directorio del scout y la carpeta raíz del repo.

.DESCRIPTION
    Los dos renombrados comparten bloqueo: Windows no deja renombrar un directorio que algún
    proceso tenga como directorio de trabajo. Así que esto se corre **con el harness cerrado**
    y con las ventanas que estén dentro de esas carpetas también cerradas (una terminal, el
    Explorador…).

      1. `jevalon-hub-scout` -> `jevalan-hub-scout`: el proyecto hermano. Su contenido ya está
         renombrado; sólo le faltaba el nombre del directorio.
      2. La carpeta raíz del repo, que es el paso que invalida la sesión, así que va el
         último: delega en `rename-root-folder.ps1`, que además pone al día la tarea del
         daemon (su `WorkingDirectory` apunta a la carpeta vieja) y comprueba `/healthz`.

    Si el scout sigue retenido, avisa y **sigue con la raíz** en vez de abortar: son
    independientes y la raíz es el paso con más valor. El de la raíz es idempotente, así que
    volver a lanzar esto cuando el scout se libere no rompe nada.

.PARAMETER Apply
    Hace los cambios. Sin este conmutador sólo comprueba y enseña el plan.

.EXAMPLE
    pwsh E:\workspace\personal\jevalon\scripts\finish-rename.ps1
    Enseña el plan de los dos, sin tocar nada.

.EXAMPLE
    pwsh E:\workspace\personal\jevalon\scripts\finish-rename.ps1 -Apply
    Lo hace. Con el harness cerrado y desde una terminal que no esté dentro de esas carpetas.
#>
[CmdletBinding()]
param(
    [string]$ScoutViejo = 'E:\workspace\personal\jev\jevalon-hub-scout',
    [string]$ScoutNuevo = 'E:\workspace\personal\jev\jevalan-hub-scout',
    [string]$Raiz = 'E:\workspace\personal\jevalon',
    [string]$Nueva = 'E:\workspace\personal\jevalan',
    [string]$NombreTarea = 'jevalan-daemon',
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

# --- 1. el directorio del scout ---------------------------------------------------------

Write-Host ''
Write-Host '=== 1. proyecto hermano: el directorio del scout ===' -ForegroundColor Cyan

if ((Test-Path -LiteralPath $ScoutNuevo) -and -not (Test-Path -LiteralPath $ScoutViejo)) {
    Write-Host "  ya renombrado: $ScoutNuevo" -ForegroundColor Green
}
elseif (-not (Test-Path -LiteralPath $ScoutViejo)) {
    Write-Warning "  no existe ni $ScoutViejo ni ${ScoutNuevo}: me lo salto"
}
elseif (-not $Apply) {
    Write-Host "  $ScoutViejo"
    Write-Host "     ->   $ScoutNuevo"
}
else {
    try {
        Rename-Item -LiteralPath $ScoutViejo -NewName (Split-Path $ScoutNuevo -Leaf) -ErrorAction Stop
        Write-Host "  renombrado: $ScoutViejo -> $ScoutNuevo" -ForegroundColor Green
        Write-Host '  (su repositorio git tiene el rename de contenido sin commitear)' -ForegroundColor Yellow
    }
    catch {
        Write-Warning "  no se pudo renombrar, ¿queda algo abierto dentro?: $($_.Exception.Message)"
        Write-Warning '  sigo con la carpeta raíz, que es independiente'
    }
}

# --- 2. la carpeta raíz del repo --------------------------------------------------------

Write-Host ''
Write-Host '=== 2. carpeta raíz del repo ===' -ForegroundColor Cyan

$raizScript = Join-Path $PSScriptRoot 'rename-root-folder.ps1'
if (-not (Test-Path -LiteralPath $raizScript)) { throw "No encuentro $raizScript" }
& $raizScript -Raiz $Raiz -Nueva $Nueva -NombreTarea $NombreTarea -Apply:$Apply
