# Modelos System One en local

Cómo levantar en esta máquina los modelos de decisión locales y engancharlos a jevalan como backends. Así se puede probar todo (hook, flujos, laboratorio) **sin que salga nada hacia la nube**.

Máquina de referencia: RTX 3060 Ti (**8 GB de VRAM**), 47 GB de RAM, Windows 11. Los pesos de Hugging Face se guardan en `C:\Users\<usuario>\.cache\huggingface\hub` (disco C:), y los entornos en `G:\dev\jev` desde la mudanza del 2026-10-10 — antes vivían en `E:\workspace\personal\jev`, ruta de la que solo queda una carpeta con los entornos bloqueados por los servidores que estén en marcha. **Arranca los modelos desde `G:`.**

## Resumen

| Modelo | Repo local | Puerto | Dispositivo | Tamaño | Notas |
|---|---|---|---|---|---|
| **Kev-4B** | `G:\dev\jev\kev` | 8009 | GPU (CUDA, bf16) | ~4B | El más potente de los locales; varias preguntas en una sola petición |
| **Kev-0.8B** | ídem | 8009 | GPU | ~0.8B | Plan B si el 4B no cabe o va lento |
| **Kev-9B** | ídem | 8009 | — | ~9B | **No cabe** en 8 GB de VRAM en bf16 |
| **Laya** | `G:\dev\jev\laya` | 8021 | CPU | 421M | Su venv trae torch solo para CPU; entrada máxima de 8192 tokens |
| Ollama | instalación global | 11434 | GPU | según modelo | Ya está declarado como backend `ollama` en `config.example.yaml` |

Los tres sirven `POST /v1/systemone`, el mismo contrato que Jev, así que jevalan los trata igual que a cualquier otro backend.

## Kev

Kev es una familia de modelos de decisión calibrados (Qwen3.5 con un encoder, una cabeza de punteros y calibración). Lo que más interesa aquí es que **responde varias preguntas en una sola petición**: calcula el estado una vez y lo reutiliza para todas. Según su README, Kev-4B tarda ~118 ms con 3 preguntas en una L4 (bf16).

**Nombre del modelo en la petición: `"model": "kev-latest"`.** `GET /v1/models` lo lista; es el puntero que, en el arranque comprobado el 2026-10-10, servía `jaredpalmer/kev-0.8b` (la respuesta lo confirma en `"run"`). El `defaults.model` de `config/flows/tool-risk-local.yaml` ya usa ese nombre.

Su venv ya trae torch con CUDA (`2.11.0+cu128`). Para comprobarlo:

```powershell
G:\dev\jev\kev\.venv\Scripts\python.exe -c "import torch; print(torch.__version__, torch.cuda.is_available())"
```

### Arrancar

Con su script (carga el entorno de MSVC para los kernels JIT de triton y flash-linear-attention):

```bat
cd /d G:\dev\jev\kev
serve.bat          :: Kev-4B
serve.bat 0.8b     :: Kev-0.8B
```

O directamente, sin ventana y con log (desde PowerShell). Usa **rutas absolutas**: con `cmd /c serve.bat` y una ruta relativa falla con «"serve.bat" no se reconoce como un comando interno o externo».

```powershell
$k = "G:\dev\jev\kev"
$env:HF_HUB_DISABLE_SYMLINKS = "1"
Start-Process "$k\.venv\Scripts\python.exe" -ArgumentList "-m kev.serve --run jaredpalmer/kev-4b --port 8009" `
  -WorkingDirectory $k -WindowStyle Hidden `
  -RedirectStandardOutput "$k\kev-serve.out.log" -RedirectStandardError "$k\kev-serve.err.log"
```

### Comprobar

```powershell
Get-Content G:\dev\jev\kev\kev-serve.err.log -Tail 5       # progreso de «Loading weights»
nvidia-smi --query-gpu=memory.used,memory.total --format=csv              # ¿ha subido a la GPU?
curl.exe -s -o NUL -w "%{http_code}" http://127.0.0.1:8009/               # ¿responde?
```

### Problemas conocidos

- **Se muere cargando pesos sin dejar error** (visto el 2026-10-10 con Kev-4B, al 38 %). Sospechosos: poca RAM libre durante la carga (había 9,8 GB libres con muchos procesos de Python abiertos) o el disco saturado por otro proceso. Cierra lo que sobre, reintenta y, si persiste, usa `kev-0.8b`.
- **Kev y Laya no caben juntos en la GPU de 8 GB**: por eso Laya va en CPU.

## Laya

Encoder de 421M con cabeza de decisión. Su script arranca en CPU a propósito:

```bat
G:\dev\jev\laya\serve.bat     :: :8021, LAYA_DEVICE=cpu, LAYA_PRELOAD=1
```

- Su venv trae `torch 2.14.0+cpu`. Pasarlo a GPU exige instalar torch con CUDA (~3 GB) y poner `LAYA_DEVICE=cuda`. **Comprueba antes el espacio libre en E:.**
- **Nombre del modelo:** la respuesta devuelve `"model": "laya-rl-agent"`. El campo `model` de la petición no selecciona nada (probado con `laya-latest` y con `laya-rl-agent`, ambos 200 y la misma respuesta). `GET /v1/models` da 404.
- Con entradas de más de 8192 tokens avisa (`Token indices sequence length is longer than the specified maximum`): hay que recortar los comandos largos antes de preguntarle.

## Enganchar los modelos a jevalan

Se declaran como backends en la configuración del daemon (p. ej. un `config/lab/config.local.yaml`):

```yaml
server: { addr: "127.0.0.1:8080", token_env: JEVALAN_TOKEN }
backends:
  kev:    { url: "http://127.0.0.1:8009", timeout_ms: 5000 }
  laya:   { url: "http://127.0.0.1:8021", timeout_ms: 5000 }
  ollama: { url: "http://localhost:11434", timeout_ms: 5000 }
default_backend: kev
flows_dir: ./config/flows
hub:
  capabilities_dir: ./config/capabilities
```

Con eso:

- Passthrough directo: `POST /kev/v1/systemone`, `POST /laya/v1/systemone`.
- Flujos: `defaults: { backend: kev }` en el YAML del flujo.
- Laboratorio: añadir `kev` y `laya` como targets en `config/lab/lab.yaml` y comparar con Jev usando los mismos fixtures.

**Importante:** `tool.risk` servido por Toolgate **no** puede usar estos modelos, porque Toolgate tiene la dirección de Jev escrita en su código (OpenRouter o TypeSafe). Para decidir el riesgo de herramientas en local se usa un flujo propio contra `kev`, descrito en la sección siguiente.

## tool.risk en local

Réplica sobria de Toolgate que decide con Kev, sin salir de la máquina:

- **Flujo:** `config/flows/tool-risk-local.yaml`. Dos reglas fijas (borrado recursivo de `/`, `~` o `$HOME`; descarga canalizada a un intérprete) y **un nodo `batch`** con cuatro preguntas (`destructive`, `exfiltration`, `privilege`, `secret_exposure`) que viajan en **una sola petición** a Kev; dos reglas `route` aplican los umbrales 0.55 → ask y 0.85 → deny sobre el conjunto de respuestas. Backend `kev`, modelo `kev-latest`.
- **Capacidad:** `config/capabilities-local/tool.risk.yaml` (con sus `schemas/`). Apunta a `provider: { id: jevalan-flow, flow: tool-risk-local }`.
- **Configuración del daemon:** `config/lab/config.local.yaml`, con solo los backends `kev` (:8009) y `laya` (:8021), `flows_dir: ./config/flows` y `hub.capabilities_dir: ./config/capabilities-local`. Es un fichero ignorado por git (`.gitignore`), así que no viaja con el repositorio.
- **Tarea programada:** `jevalan-daemon` ejecuta `powershell -NoProfile -WindowStyle Hidden -Command "& '…\jevalan.exe' serve --config config/lab/config.local.yaml *> '…\serve.log'"`, con directorio de trabajo el repositorio. Para volver a OpenRouter basta cambiar el argumento de vuelta a `config/lab/config.openrouter.yaml`. Al reiniciar, `Stop-ScheduledTask` no mata el `jevalan.exe` hijo: hay que terminar antes los procesos cuya ruta sea `%LOCALAPPDATA%\jevalan\bin\jevalan.exe`.
- **Arranque esperado en `serve.log`:** `flujo cargado: tool-risk-local (4 nodos)` y `capacidad cargada: tool.risk v1 (flow: jevalan-flow)`. Los avisos `flujo inválido` de `agent-guard`, `agent-wakeup` y `model-route` son esperados: referencian los backends `ollama` y `openrouter`, que esta configuración no declara.

Latencias observadas (2026-10-10, Kev-0.8B en GPU, Laya en CPU):

| Medida | Latencia |
|---|---|
| Kev, una pregunta `noul`, en frío | 373 ms |
| Kev, una pregunta `noul`, en caliente (3 llamadas) | 95–137 ms |
| Laya, una pregunta `noul` (round trip con `curl`) | 657–881 ms |
| **Antes:** `tool.risk` con las cuatro preguntas encadenadas, `git status` | 729 ms |
| **Ahora:** `tool.risk` con las cuatro preguntas en un nodo `batch`, `git status` | 254–316 ms |
| Ahora: el plugin de DSH, decisiones reales en caliente | 274–372 ms |

El nodo `batch` pide las cuatro preguntas en **una** petición a Kev: el servidor calcula el estado una vez y lo reutiliza, que es justo lo que Kev ofrece de serie. Medido contra el daemon local: una petición con cuatro preguntas por decisión, y el camino del flujo son tres nodos (`rm_root`, `pipe_sh`, `risks`).

El daemon corre en modo `shadow`: registra el veredicto en `shadow.jsonl` pero no bloquea nada.
