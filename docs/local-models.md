# Modelos System One en local

Cómo levantar en esta máquina los modelos de decisión locales y engancharlos a jevalon como backends. Así se puede probar todo (hook, flujos, laboratorio) **sin que salga nada hacia la nube**.

Máquina de referencia: RTX 3060 Ti (**8 GB de VRAM**), 47 GB de RAM, Windows 11. Los pesos de Hugging Face se guardan en `C:\Users\<usuario>\.cache\huggingface\hub` (disco C:), y los entornos en E:.

## Resumen

| Modelo | Repo local | Puerto | Dispositivo | Tamaño | Notas |
|---|---|---|---|---|---|
| **Kev-4B** | `E:\workspace\personal\jev\kev` | 8009 | GPU (CUDA, bf16) | ~4B | El más potente de los locales; varias preguntas en una sola petición |
| **Kev-0.8B** | ídem | 8009 | GPU | ~0.8B | Plan B si el 4B no cabe o va lento |
| **Kev-9B** | ídem | 8009 | — | ~9B | **No cabe** en 8 GB de VRAM en bf16 |
| **Laya** | `E:\workspace\personal\jev\laya` | 8021 | CPU | 421M | Su venv trae torch solo para CPU; entrada máxima de 8192 tokens |
| Ollama | instalación global | 11434 | GPU | según modelo | Ya está declarado como backend `ollama` en `config.example.yaml` |

Los tres sirven `POST /v1/systemone`, el mismo contrato que Jev, así que jevalon los trata igual que a cualquier otro backend.

## Kev

Kev es una familia de modelos de decisión calibrados (Qwen3.5 con un encoder, una cabeza de punteros y calibración). Lo que más interesa aquí es que **responde varias preguntas en una sola petición**: calcula el estado una vez y lo reutiliza para todas. Según su README, Kev-4B tarda ~118 ms con 3 preguntas en una L4 (bf16).

Su venv ya trae torch con CUDA (`2.11.0+cu128`). Para comprobarlo:

```powershell
E:\workspace\personal\jev\kev\.venv\Scripts\python.exe -c "import torch; print(torch.__version__, torch.cuda.is_available())"
```

### Arrancar

Con su script (carga el entorno de MSVC para los kernels JIT de triton y flash-linear-attention):

```bat
cd /d E:\workspace\personal\jev\kev
serve.bat          :: Kev-4B
serve.bat 0.8b     :: Kev-0.8B
```

O directamente, sin ventana y con log (desde PowerShell). Usa **rutas absolutas**: con `cmd /c serve.bat` y una ruta relativa falla con «"serve.bat" no se reconoce como un comando interno o externo».

```powershell
$k = "E:\workspace\personal\jev\kev"
$env:HF_HUB_DISABLE_SYMLINKS = "1"
Start-Process "$k\.venv\Scripts\python.exe" -ArgumentList "-m kev.serve --run jaredpalmer/kev-4b --port 8009" `
  -WorkingDirectory $k -WindowStyle Hidden `
  -RedirectStandardOutput "$k\kev-serve.out.log" -RedirectStandardError "$k\kev-serve.err.log"
```

### Comprobar

```powershell
Get-Content E:\workspace\personal\jev\kev\kev-serve.err.log -Tail 5       # progreso de «Loading weights»
nvidia-smi --query-gpu=memory.used,memory.total --format=csv              # ¿ha subido a la GPU?
curl.exe -s -o NUL -w "%{http_code}" http://127.0.0.1:8009/               # ¿responde?
```

### Problemas conocidos

- **Se muere cargando pesos sin dejar error** (visto el 2026-10-10 con Kev-4B, al 38 %). Sospechosos: poca RAM libre durante la carga (había 9,8 GB libres con muchos procesos de Python abiertos) o el disco saturado por otro proceso. Cierra lo que sobre, reintenta y, si persiste, usa `kev-0.8b`.
- **Kev y Laya no caben juntos en la GPU de 8 GB**: por eso Laya va en CPU.

## Laya

Encoder de 421M con cabeza de decisión. Su script arranca en CPU a propósito:

```bat
E:\workspace\personal\jev\laya\serve.bat     :: :8021, LAYA_DEVICE=cpu, LAYA_PRELOAD=1
```

- Su venv trae `torch 2.14.0+cpu`. Pasarlo a GPU exige instalar torch con CUDA (~3 GB) y poner `LAYA_DEVICE=cuda`. **Comprueba antes el espacio libre en E:.**
- Con entradas de más de 8192 tokens avisa (`Token indices sequence length is longer than the specified maximum`): hay que recortar los comandos largos antes de preguntarle.

## Enganchar los modelos a jevalon

Se declaran como backends en la configuración del daemon (p. ej. un `lab/config.local.yaml`):

```yaml
server: { addr: "127.0.0.1:8080", token_env: JEVALON_TOKEN }
backends:
  kev:    { url: "http://127.0.0.1:8009", timeout_ms: 5000 }
  laya:   { url: "http://127.0.0.1:8021", timeout_ms: 5000 }
  ollama: { url: "http://localhost:11434", timeout_ms: 5000 }
default_backend: kev
flows_dir: ./flows
hub:
  capabilities_dir: ./capabilities
```

Con eso:

- Passthrough directo: `POST /kev/v1/systemone`, `POST /laya/v1/systemone`.
- Flujos: `defaults: { backend: kev }` en el YAML del flujo.
- Laboratorio: añadir `kev` y `laya` como targets en `lab/lab.yaml` y comparar con Jev usando los mismos fixtures.

**Importante:** `tool.risk` servido por Toolgate **no** puede usar estos modelos, porque Toolgate tiene la dirección de Jev escrita en su código (OpenRouter o TypeSafe). Para decidir el riesgo de herramientas en local hace falta servir `tool.risk` con un flujo propio contra `kev` (pendiente).
