# Instalación del hook de Claude Code en esta máquina (Windows)

Cómo está montado el hook `PreToolUse` en modo sombra y cómo actualizarlo. El diseño está en `docs/architecture.md`, sección 6.

## Piezas instaladas

| Pieza | Dónde |
|---|---|
| Binario estable (lo usan hook y daemon) | `%LOCALAPPDATA%\jevalon\bin\jevalon.exe` |
| Hook global | `~/.claude/settings.json` → `PreToolUse`, matcher `*`, `jevalon.exe hook claude-code --mode shadow` |
| Daemon | tarea programada `jevalon-daemon` (al iniciar sesión), cwd = repo, `serve --config lab/config.openrouter.yaml` |
| Salida del daemon | `%LOCALAPPDATA%\jevalon\serve.log` |
| Descubrimiento (addr + token) | `%LOCALAPPDATA%\jevalon\daemon.json` |
| Registro sombra | `%LOCALAPPDATA%\jevalon\shadow.jsonl` |

El hook apunta a una **copia** del binario, nunca a `target/`: un `cargo clean` o una compilación a medias no deben romper todas las sesiones de Claude Code.

La TUI toma el token de `daemon.json` cuando no se le pasa `--token`, ni hay `JEVALON_TOKEN` ni `.env`, así que `jevalon tui` funciona desde cualquier carpeta.

## Sustituir el .exe tras recompilar

```powershell
cargo build --release -p jevalon
./scripts/update-installed-binary.ps1
```

### Si falla con «el proceso no tiene acceso al archivo porque está siendo utilizado por otro proceso»

Windows no deja sobrescribir un `.exe` que se está ejecutando, y la copia estable la usan **el daemon** (siempre) y **el hook** (un instante en cada herramienta). El script ya lo resuelve; a mano es:

```powershell
Stop-ScheduledTask jevalon-daemon                 # 1. parar el daemon
Get-Process jevalon | Select-Object Id, Path      # 2. ¿queda alguno? (p. ej. un serve lanzado a mano)
Copy-Item target\release\jevalon.exe "$env:LOCALAPPDATA\jevalon\bin\jevalon.exe" -Force
Start-ScheduledTask jevalon-daemon                # 3. arrancarlo de nuevo
```

Si la copia sigue fallando, es un hook en curso: espera un segundo y repite. Mientras el daemon está parado, el hook en modo sombra no molesta: apunta `"sin daemon"` y sale.

## Gestionar el daemon

```powershell
Start-ScheduledTask jevalon-daemon
Stop-ScheduledTask jevalon-daemon
Get-Content "$env:LOCALAPPDATA\jevalon\serve.log" -Tail 20
Unregister-ScheduledTask jevalon-daemon -Confirm:$false   # quitarlo del todo
```

## Desinstalar el hook

Quitar la entrada `jevalon.exe` de `PreToolUse` en `~/.claude/settings.json` (o desactivarla desde `/hooks`).
