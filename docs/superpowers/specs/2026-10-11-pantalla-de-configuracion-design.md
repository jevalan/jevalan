# Pantalla de configuración y `jevalan servers` — Diseño

Fecha: 2026-10-11
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-10-10-hub-product-and-standard-design.md`, `2026-10-08-jev-lab-design.md`, `2026-10-07-system-one-core-design.md`
Referencia: [`docs/local-models.md`](../../local-models.md) — cómo se levantan hoy Kev y Laya a mano

## 1. Contexto y propósito

Kev (`:8009`) y Laya (`:8021`) son los modelos de decisión locales: sirven `POST /v1/systemone`, y son los backends que declara `config/lab/config.local.yaml`. Hoy se levantan a mano —`serve.bat` en `G:\`, la tarea programada `jevalan-daemon` para el daemon— y desde jevalan no hay forma de saber qué servidores están vivos, con qué configuración corre el daemon, ni por qué un backend aparece en la topología sin conectar.

El 2026-10-11 eso costó una sesión de diagnóstico: un `jevalan tui` convocó su propio daemon **sin `--config`** (valores por defecto: solo `ollama`), `jevalan tui --config …` habría ignorado el fichero en silencio porque ya había daemon en el puerto, y Laya no arrancaba porque los shims `.venv\Scripts\*.exe` conservan la ruta absoluta anterior a la mudanza a `G:` y morían con `No pyvenv.cfg file`. Nada de eso se veía desde jevalan.

Propósito: que jevalan sepa **qué servidores locales existen, si están vivos, cómo se arrancan, y con qué configuración corre su daemon**; y que pueda arrancarlos, pararlos y editar y guardar esa configuración sin salir de la TUI.

Éxito =

1. `jevalan tui` dice a qué daemon está conectada, con qué pid y con qué fichero de config; un `--config` que no se puede aplicar se avisa en vez de silenciarse.
2. Un backend declarado sin servidor vivo detrás (hoy: `ollama`) se señala como tal, con el motivo.
3. `jevalan servers up kev` levanta Kev **desacoplado** (sobrevive al cierre de jevalan), espera a que el puerto conteste, y si el proceso muere antes de tiempo enseña la cola del log.
4. Editar los valores de `config/lab/config.local.yaml` desde la pantalla y guardarlos **conserva los comentarios** y no puede producir un YAML que el daemon luego rechace.

## 2. Fuera de alcance

- **Supervisión**: no hay reinicio automático tras caída, ni health-checks periódicos, ni límites de memoria o GPU.
- **Secretos**: no se editan `.env` ni los valores de `api_key_env`; el registro no guarda claves.
- **Backends remotos**: `typesafe` y `openrouter` no se arrancan (no son procesos locales).
- **Flujos**: editarlos sigue siendo `jevalan edit`.
- **Instalar modelos**: el registro apunta a instalaciones que ya existen.
- **Cambios en el daemon más allá de §6.1**: ninguna ruta nueva, ningún campo nuevo en su `Config`.

## 3. El registro: `servers.yaml`

Fichero propio de jevalan, no la config del daemon. La razón es dura: `RawConfig` y `RawBackend` llevan `deny_unknown_fields` ([`config.rs:67`](../../../src/crates/jevalan-daemon/src/config.rs#L67), [`config.rs:93`](../../../src/crates/jevalan-daemon/src/config.rs#L93)), así que un `launch:` dentro de `backends.<n>` obliga a tocar el daemon y a reconstruirlo, o el daemon deja de arrancar. Y el daemon no necesita saber *cómo* se arranca un servidor: solo su `url`.

```yaml
# Cómo levantar los servidores de modelos locales en esta máquina.
# La clave de cada servidor es el nombre del backend en la config del daemon.
config: 'config/lab/config.local.yaml'   # el fichero que edita la pantalla; se recuerda aquí
servers:
  kev:
    port: 8009
    command: 'G:\dev\jev\kev\serve.bat 0.8b'   # se ejecuta con `cmd /c`: así sigue valiendo vcvars64
    cwd: 'G:\dev\jev\kev'
    env: { HF_HUB_DISABLE_SYMLINKS: "1" }
    ready_ms: 180000                            # Kev tarda 1-2 min en cargar pesos
    log: 'kev-serve.log'                        # relativo a `cwd`; se añade, no se trunca
  laya:
    port: 8021
    command: 'G:\dev\jev\laya\serve.bat'
    cwd: 'G:\dev\jev\laya'
    ready_ms: 120000
    log: 'laya-serve.log'
```

- **Ruta por defecto**: `./servers.yaml`; se puede cambiar con `--servers <ruta>`.
- **`config`** es el fichero del daemon que la pantalla abre para editar, recordado entre arranques. Es un dato de la pantalla, no del daemon: el daemon publica el suyo en `daemon.json` (§6.1), y `status` avisa si no coinciden.
- **Emparejamiento por nombre**: `servers.kev` habla del backend `kev` de la config del daemon. Ni el registro conoce el fichero de config ni al revés; el cruce lo hace `status` (§5.1).
- **`command` es una línea de shell**, no `program`+`args`. Es lo que permite seguir usando los `serve.bat` que ya funcionan (con su `vcvars64` y su `.venv`), y evita el infierno de comillas de rutas con espacios.
- **`.pid`**: `%LOCALAPPDATA%\jevalan\servers\<nombre>.pid` — el mismo directorio de datos que ya usa `daemon.json` ([`discovery.rs:8`](../../../src/crates/jevalan-daemon/src/discovery.rs#L8)).
- **`port` es obligatorio**: es la única señal de vida que funciona con los dos servidores (Laya devuelve 404 en `/` y en `/v1/models`; Kev expone `/v1/models`).

## 4. Piezas y límites

```
src/crates/jevalan-servers/          # nuevo: lógica, sin UI
  registro.rs                    # leer/escribir servers.yaml; validación del registro
  proceso.rs                     # arrancar/parar desacoplado, .pid, sonda de puerto, cola del log
  borrador.rs                    # borrador de la config del daemon: validar + parchear el texto
src/crates/jevalan-tui/src/screens/config.rs   # nuevo: la pantalla
src/crates/jevalan/src/servers.rs    # nuevo: subcomando `jevalan servers …`
```

- `jevalan-tui` **depende de** `jevalan-servers`; nunca al revés. La lógica no pinta nada y se puede probar sin terminal.
- El subcomando vive en el binario `jevalan`, junto a `serve`, `edit` y `hook` ([`main.rs:24`](../../../src/crates/jevalan/src/main.rs#L24)).
- El registro y el borrador usan `jevalan_daemon::config::load` (ya es función de librería, [`config.rs:106`](../../../src/crates/jevalan-daemon/src/config.rs#L106)): **la validación es la del propio daemon**, no una copia.

### 4.1 API de `jevalan-servers`

```rust
pub struct Servidor { pub nombre: String, pub port: u16, pub command: String,
                      pub cwd: PathBuf, pub env: BTreeMap<String, String>,
                      pub ready_ms: u64, pub log: PathBuf }

pub enum Estado { Listo, Cargando, Caido, PuertoAjeno { pid: u32 }, SinArrancar }

/// El registro entero: el `config:` que se recuerda entre arranques y los servidores por nombre.
pub struct Registro { pub config: Option<PathBuf>, pub servers: BTreeMap<String, Servidor> }

pub fn leer(ruta: &Path) -> Result<Registro, String>;
pub fn escribir(ruta: &Path, reg: &Registro) -> Result<(), String>;
pub fn estado(s: &Servidor) -> Estado;                 // pid + sonda TCP, sin tocar la red más allá de localhost
pub fn arrancar(s: &Servidor) -> Result<(), String>;   // desacoplado; devuelve en cuanto lanza
pub fn esperar(s: &Servidor) -> Estado;                // sondea el puerto hasta `s.ready_ms`
pub fn parar(s: &Servidor) -> Result<bool, String>;    // solo el pid del .pid; false si ya no estaba
pub fn cola_log(s: &Servidor, lineas: usize) -> Vec<String>;

/// Un valor a reescribir dentro del bloque `backends:` de la config. Solo valores: nunca
/// se añaden ni se quitan backends desde la pantalla (eso cambia el conjunto, no un valor).
pub struct Cambio { pub backend: String, pub clave: String, pub valor: String }

pub fn validar(texto: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String>;
pub fn parchear(texto: &str, cambios: &[Cambio]) -> Result<String, String>;
```

## 5. Comportamiento

### 5.1 `status`

Por cada servidor del registro: ¿el `.pid` apunta a un proceso vivo? ¿contesta el puerto? Y **el cruce con la config del daemon**:

```
kev    :8009  listo        backend «kev» → http://127.0.0.1:8009  ✔
laya   :8021  cargando     backend «laya» → http://127.0.0.1:8021  ✔
ollama :11434 sin arrancar  backend «ollama» → http://localhost:11434  ✖ no hay servidor en el registro
```

Es decir: se distinguen las tres causas de "aparece pero no conecta" — backend sin servidor en el registro, servidor caído, y servidor vivo en un puerto que no es el que declara el backend.

### 5.2 `up`

1. Comprueba el puerto: si ya contesta, no lanza nada y lo dice (con el pid dueño, si se puede leer).
2. Lanza `cmd /c <command>` con el `cwd` y el `env` del registro, sin consola y con stdout/stderr **añadidos** al `log`.
3. Escribe el `.pid`.
4. Sondea el puerto hasta `ready_ms`, informando del estado (`cargando` ← es el estado normal de Kev durante 1-2 min).
5. Si el proceso muere antes de que el puerto conteste, `up` falla y **enseña la cola del log** — el caso `No pyvenv.cfg file` de hoy se leería tal cual en pantalla.

Al terminar jevalan, el servidor sigue vivo: `up` no crea un hijo que herede la consola.

### 5.3 `down`

Mata el pid del `.pid` y borra el fichero. Nunca mata "lo que ocupe el puerto": si el puerto lo ocupa un proceso ajeno, se informa y no se toca. Un `.pid` caduco (proceso que ya no existe) se limpia y se dice.

### 5.4 Guardar la config del daemon

- `validar` = `config::load` sobre el texto en borrador, con el mismo `env` (`.env` + entorno) que usaría `serve`. Un error de validación se enseña tal cual (los mensajes ya son claros y están en español).
- `parchear` = **edición del texto original**, no re-serialización: `serde_yaml` no conserva comentarios, y `config/lab/config.local.yaml` está comentado. Se reutiliza el enfoque de [`jevalan-edit/src/patch.rs`](../../../src/crates/jevalan-edit/src/patch.rs) (tramos + parches) aplicado al bloque `backends:`. En los ficheros actuales cada backend es un mapa en línea (`kev: { url: …, timeout_ms: … }`), así que el parche es por línea.
- Si una entrada no se reconoce (mapa en bloque, anclas, `<<:`), el guardado **se niega** con un mensaje explícito en vez de reescribir el fichero perdiendo comentarios.
- El fichero a editar se elige en la pantalla y se recuerda entre arranques (en el propio `servers.yaml`, bajo `config:`).

### 5.5 La pantalla

Tecla `c` desde el dashboard; `s` arranca, `x` para, `e` edita el valor seleccionado, `w` guarda, `r` reinicia el daemon, `Esc` vuelve. El lanzamiento y la espera van en un hilo aparte y el estado se refresca en `Msg::Tick` ([`screen.rs:21`](../../../src/crates/jevalan-tui/src/screen.rs#L21)): **`up` no puede bloquear el bucle de dibujo** durante dos minutos.

### 5.6 Reiniciar el daemon (`r`)

Mata el pid de `daemon.json` y relanza `serve --config <fichero elegido>` **con el mismo ejecutable que corría** (ruta de la imagen de ese pid), desacoplado. Pide confirmación explícita: es lo único destructivo del diseño. Si el daemon lo había lanzado la tarea programada `jevalan-daemon`, el relanzado queda fuera de la tarea; la pantalla lo dice.

## 6. Cambios fuera de `jevalan-servers`

### 6.1 `daemon.json` publica su fichero de config

`render` pasa de `{addr, token, pid}` a `{addr, token, pid, config}` ([`discovery.rs:19`](../../../src/crates/jevalan-daemon/src/discovery.rs#L19)); `config` es la ruta con la que se cargó, o `null` si fueron los valores por defecto. Es el único cambio en el daemon, y sin él la TUI no puede contestar "¿con qué config corre esto?".

### 6.2 `live.rs`: decir la verdad en vez de convocar en silencio

- La cabecera de la TUI muestra el daemon al que está conectada (addr, pid) y su fichero de config.
- Si hay daemon y se pasó `--config`, se avisa de que **no se aplica** (hoy se ignora sin más, [`live.rs:44`](../../../src/crates/jevalan/src/live.rs#L44)).
- Si no hay daemon y se convoca uno propio, la cabecera lo dice (`daemon propio`, con su config o `valores por defecto`), que es justo lo que faltaba hoy para entender "solo aparece ollama".

## 7. Errores y casos límite

| Caso | Qué hace |
|---|---|
| El venv se movió y el shim falla (`No pyvenv.cfg file`) | `up` detecta la muerte temprana y enseña la cola del log |
| El puerto lo ocupa un proceso ajeno | Se informa con el pid y **no se mata** |
| `.pid` caduco | `status` lo detecta y lo limpia |
| Carga lenta (Kev: 1-2 min) | Estado `cargando` hasta `ready_ms`; nunca un timeout ciego |
| Backend sin servidor en el registro (`ollama`) | Se señala en `status` con el motivo |
| `command` inexistente o `cwd` que no existe | Falla antes de lanzar, con la ruta que falta |
| El fichero de config no se puede parchear sin perder comentarios | Se niega a guardar y lo explica |
| jevalan corre dentro de un *job object* que mata a sus hijos | `up` intenta desacoplarse del job y, si el sistema no lo permite, lo dice al arrancar |

## 8. Pruebas

- **Unitarias** (sin procesos): parseo y validación del registro; sonda de puerto contra un listener de prueba; `.pid` vivo/caduco; `parchear` conservando comentarios y orden (con `config/lab/config.local.yaml` como caso real); `validar` rechazando lo que el daemon rechaza (`deny_unknown_fields`, `default_backend` inexistente, `url` no http).
- **Integración**: `up` + `estado` + `down` sobre un comando largo trivial (`cmd /c ping -n 30 127.0.0.1`) que comprueba `.pid`, sonda y muerte.
- **Manual** (guion en `docs/local-development.md`): arrancar Kev y Laya desde la pantalla; comprobar `tool-risk-local` de extremo a extremo con los cuatro casos de referencia (`git status` → `allow`, `rm -rf /` → `deny`, `curl | sh` → `ask`, `Get-Content .env` → `ask`); y forzar el caso del venv roto para ver el mensaje.

## 9. Riesgos y trabajo en curso

- **El árbol está a medio migrar a manifest v2** (véase `AGENTS.md` §8): `cargo test --workspace` no pasa hoy, y hay otro agente trabajando en el repo (`src/crates/jevalan/src/main.rs`, `src/crates/jevalan-hub/src/capability.rs`). Este diseño toca `main.rs` (subcomando nuevo) y `jevalan-tui`, así que la implementación debe empezar cuando ese trabajo haya aterrizado, o coordinarse.
- **Laya escucha en `0.0.0.0:8021`**, no en `127.0.0.1` (medido el 2026-10-11): el servidor de modelos queda expuesto a la red local. El registro no lo cambia, pero `status` puede señalarlo y conviene corregir el `serve.bat` de Laya.
- **El binario que corre el daemon suele ser el instalado** (`%LOCALAPPDATA%\jevalan\bin\jevalan.exe`), no el del repositorio: `r` relanza la imagen del pid vivo, que es lo honesto, pero significa que un cambio recién compilado no entra hasta reinstalar.

## 10. Alternativas descartadas

- **La TUI como supervisora** (arrancar Kev/Laya como hijos de `jevalan tui`): cerrar la TUI mataría modelos que tardan uno o dos minutos en cargar, y un Ctrl+C en la interfaz sería un `kill` accidental.
- **El registro dentro de la config del daemon**: obliga a tocar el daemon y a reconstruirlo por `deny_unknown_fields`, y mezcla "dónde está el backend" con "cómo se arranca en esta máquina".
- **El daemon como supervisor** (`/v1/servers`): convertiría la tarea programada oculta en padre de los procesos de GPU, repitiendo el dolor documentado de que `Stop-ScheduledTask` no mata al hijo.
- **Rutas nuevas en el daemon para consultar backends**: innecesarias; la pantalla tiene la config, el registro y los puertos en local.
