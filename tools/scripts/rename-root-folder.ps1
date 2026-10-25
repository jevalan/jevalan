#Requires -Version 7.2
<#
.SYNOPSIS
    Renombra la carpeta raíz del repo (`jevalon` -> `jevalan`) y pone al día la tarea del daemon.

.DESCRIPTION
    Tiene que correrse con el harness CERRADO y desde una terminal que NO esté dentro de la
    carpeta. Los dos motivos son el mismo: Windows no deja renombrar un directorio que algún
    proceso tenga como directorio de trabajo, y el harness —y cualquier terminal abierta ahí—
    lo tiene. Es el bloqueo que también sufría el directorio del scout.

    El orden importa, y por este motivo:

      1. parar la tarea del daemon — su `WorkingDirectory` apunta a la carpeta vieja, y si se
         renombra sin tocarla el daemon arranca en una ruta que ya no existe: `serve` no
         encuentra `config/lab/config.local.yaml` y muere,
      2. salir de la carpeta (si no, la retiene este mismo proceso) y renombrarla,
      3. recrear la tarea con el `WorkingDirectory` nuevo,
      4. arrancarla y comprobar `/healthz`.

    Es idempotente: si la carpeta ya está renombrada, no falla; se limita a comprobar que la
    tarea apunte a la ruta nueva y que el daemon conteste.

    Lo que NO hace, y queda a mano: el registro de workspaces del harness
    (`~/.dsh/storages/workspace.json`) sigue apuntando a la ruta vieja. Se arregla solo al
    volver a abrir la carpeta nueva desde la interfaz.

.PARAMETER Apply
    Hace el cambio. Sin este conmutador sólo comprueba y enseña el plan.

.EXAMPLE
    pwsh E:\workspace\personal\jevalon\scripts\rename-root-folder.ps1
    Comprueba el estado y enseña el plan, sin tocar nada.

.EXAMPLE
    pwsh E:\workspace\personal\jevalon\scripts\rename-root-folder.ps1 -Apply
    Lo hace. Con el harness cerrado y desde una terminal que no esté dentro del repo.
#>
[CmdletBinding()]
param(
    [string]$Raiz = 'E:\workspace\personal\jevalon',
    [string]$Nueva = 'E:\workspace\personal\jevalan',
    [string]$NombreTarea = 'jevalan-daemon',
    [switch]$Apply
)

$ErrorActionPreference = 'Stop'

# --- Estado: ¿queda algo por hacer, o ya está? -------------------------------------------

$yaRenombrada = (Test-Path -LiteralPath $Nueva) -and -not (Test-Path -LiteralPath $Raiz)

if (-not $yaRenombrada) {
    if (-not (Test-Path -LiteralPath $Raiz)) { throw "No existe la carpeta $Raiz ni la nueva $Nueva" }
    if (Test-Path -LiteralPath $Nueva) { throw "Ya existe ${Nueva}: revísalo a mano antes de seguir" }
    if (-not (Test-Path -LiteralPath (Join-Path $Raiz 'Cargo.toml'))) {
        throw "$Raiz no parece la raíz del repo: falta Cargo.toml"
    }
}

# Ojo con el nombre: el parámetro NO puede llamarse como la variable que guarda la tarea.
# Los nombres de variable de PowerShell no distinguen mayúsculas, así que un `[string]$Tarea`
# convertiría el objeto de la tarea a texto al asignarlo, y `$tarea.Actions` sería nulo.
$tarea = Get-ScheduledTask -TaskName $NombreTarea -ErrorAction SilentlyContinue
if (-not $tarea) {
    Write-Warning "No encuentro la tarea '$NombreTarea': se renombrará la carpeta y no se tocará ninguna tarea."
}
$cwdTarea = if ($tarea) { $tarea.Actions[0].WorkingDirectory } else { $null }
$tareaDesfasada = $tarea -and ($cwdTarea -ne $Nueva)

Write-Host ''
if ($yaRenombrada) {
    Write-Host "Carpeta : $Nueva  (ya renombrada)" -ForegroundColor Green
} else {
    Write-Host "Carpeta : $Raiz"
    Write-Host "     ->   $Nueva"
}
if ($tarea) {
    if ($tareaDesfasada) {
        Write-Host "Tarea   : $NombreTarea  (WorkingDirectory actual: $cwdTarea)"
        Write-Host "          se recreará con WorkingDirectory = $Nueva"
    } else {
        Write-Host "Tarea   : $NombreTarea  (ya apunta a $Nueva)" -ForegroundColor Green
    }
}
Write-Host ''

if (-not ($yaRenombrada -and -not $tareaDesfasada)) {
    if (-not $Apply) {
        Write-Host 'Simulación: no se ha tocado nada. Repite con -Apply, con el harness cerrado.' -ForegroundColor Yellow
        return
    }
} else {
    Write-Host 'Nada que hacer aquí.' -ForegroundColor Green
    return
}

# --- 1. parar el daemon -----------------------------------------------------------------

if ($tarea) {
    Stop-ScheduledTask -TaskName $NombreTarea -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    $vivos = Get-Process jevalan -ErrorAction SilentlyContinue
    if ($vivos) { $vivos | Stop-Process -Force; "daemon parado: $($vivos.Count) proceso(s)" }
}

# --- 2. salir de la carpeta y renombrarla -----------------------------------------------

if (-not $yaRenombrada) {
    # Si este proceso tiene la carpeta como directorio de trabajo, la retiene y el renombrado
    # falla. Se sale a la carpeta padre antes de intentarlo.
    Set-Location -LiteralPath (Split-Path -Parent $Raiz)

    try {
        Rename-Item -LiteralPath $Raiz -NewName (Split-Path $Nueva -Leaf) -ErrorAction Stop
        "renombrada: $Raiz -> $Nueva"
    }
    catch {
        throw @"
No se pudo renombrar la carpeta: $($_.Exception.Message)

Cierra TODAS las ventanas del harness y cualquier terminal que esté dentro de $Raiz,
y lanza esto desde otra carpeta (por ejemplo, desde C:\). Mientras algo la tenga como
directorio de trabajo, Windows no cede.
"@
    }
}

# --- 3. recrear la tarea con el WorkingDirectory nuevo -----------------------------------

if ($tareaDesfasada) {
    $a = $tarea.Actions[0]
    Register-ScheduledTask -TaskName $NombreTarea -Force `
        -Action (New-ScheduledTaskAction -Execute $a.Execute -Argument $a.Arguments -WorkingDirectory $Nueva) `
        -Trigger $tarea.Triggers `
        -Principal $tarea.Principal `
        -Settings $tarea.Settings | Out-Null
    'tarea recreada con el WorkingDirectory nuevo'
}

# --- 4. arrancar y comprobar ------------------------------------------------------------

if ($tarea) {
    Start-ScheduledTask -TaskName $NombreTarea
    Start-Sleep -Seconds 6
    try { 'healthz: ' + (Invoke-WebRequest -Uri 'http://127.0.0.1:8080/healthz' -TimeoutSec 8).Content }
    catch { "healthz fallo: $($_.Exception.Message)" }
    Get-ChildItem "$env:LOCALAPPDATA\jevalan" -Force -ErrorAction SilentlyContinue | Select-Object Name,Length | Format-Table -AutoSize
}

Write-Host ''
Write-Host 'Hecho.' -ForegroundColor Green
Write-Host 'Al volver a abrir el harness, ábrelo en la carpeta nueva: el registro de workspaces'
Write-Host 'todavía apunta a la ruta vieja, y se corrige solo al abrirla.'
