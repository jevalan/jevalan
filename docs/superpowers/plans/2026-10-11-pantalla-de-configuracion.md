# Pantalla de configuración y `jevalan servers` — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que jevalan sepa qué servidores de modelos locales existen, si están vivos, cómo se arrancan y con qué configuración corre su daemon; y que la TUI pueda arrancarlos, pararlos y editar esa configuración sin salir de ella.

**Architecture:** Un crate nuevo, `jevalan-servers`, con la lógica y sin UI (registro `servers.yaml`, procesos desacoplados con `.pid`, sonda de puerto, borrador de la config del daemon por parches). La TUI depende de él y añade una pantalla; el binario añade el subcomando `jevalan servers`. El daemon solo cambia en una cosa: `daemon.json` publica la ruta de su fichero de config.

**Tech Stack:** Rust 2024 (workspace, `rust-version = 1.89`), `serde`/`serde_yaml`, `ratatui` 0.30 + `rataflow` (la TUI), `std::net::TcpStream` para la sonda, `cmd /c` para lanzar. Sin dependencias nuevas fuera de las que ya usa el workspace.

**Spec:** [`docs/superpowers/specs/2026-10-11-pantalla-de-configuracion-design.md`](../specs/2026-10-11-pantalla-de-configuracion-design.md)

## Global Constraints

- **Idioma**: comentarios, doc-comments y mensajes de la CLI en **español ceremonioso**; las guías de desarrollo en inglés; las specs en español. Se imita el fichero que se toca, no se convierte.
- **Validación**: la config del daemon se valida con `jevalan_daemon::config::load` —**la autoridad es el propio daemon**, nunca una copia de sus reglas—.
- **Nada de `deny_unknown_fields`**: la config del daemon y sus backends lo llevan. No se le añaden campos: el registro vive en su propio fichero (`servers.yaml`).
- **Edición del texto, no reserialización**: `serde_yaml` no conserva comentarios y `config/lab/config.local.yaml` está comentado. El borrador parchea el texto.
- **El registro no guarda secretos**: ni claves ni valores de `api_key_env`.
- **Calidad por tarea**: `cargo fmt --all -- --check`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>` **y `cargo doc -p <crate> --no-deps`** en verde antes de commitear. La cuarta no es adorno: `clippy --all-targets` no mira la documentación, y en la tarea 1 un enlace intra-doc a un elemento privado solo lo delató `cargo doc`.
- **Compilación**: `$env:CARGO_TARGET_DIR = "$env:TEMP\jevalan-servers-target"` (el `target/` del repo y `G:` dan problemas de permisos; véase `AGENTS.md` §2).
- **El árbol está a medio migrar a manifest v2** (`AGENTS.md` §8): `cargo test --workspace` **no** pasa por causas ajenas. La puerta de cada tarea es **su** crate, no el workspace.

## Review Focus

Las cinco cosas que más probablemente le muerdan a quien use esto, y la tarea que las fija con un test:

1. **Un proceso ajeno ocupando el puerto declarado** — el usuario espera que se le diga quién lo ocupa y que **no se mate**. → Task 2 (`estado` → `PuertoAjeno`) y Task 3 (`parar` no toca lo que no arrancó).
2. **Arrancar dos veces seguidas** — el usuario espera que no se lance un segundo proceso sobre un puerto ya ocupado. → Task 3 (`arrancar` con el puerto contestando no lanza nada).
3. **Un `.pid` caduco** (proceso muerto, fichero huérfano) — el usuario espera que se limpie y que no se le informe de un servidor «listo» que no existe. → Task 2.
4. **Editar una config que el daemon rechazaría, o que tiene comentarios** — el usuario espera no perder los comentarios y no poder escribir un YAML que rompa el arranque. → Task 4 (validar con `config::load` + negarse si un tramo no se reconoce).
5. **Un servidor que tarda dos minutos (Kev)** — el usuario espera ver «cargando», no un cuelgue ni un timeout ciego. → Task 3 (`esperar` con `ready_ms`) y Task 7 (el lanzamiento va en un hilo aparte: `up` no puede bloquear el bucle de dibujo).

---

### Task 1: El crate `jevalan-servers` y el registro `servers.yaml`

**Files:**
- Create: `src/crates/jevalan-servers/Cargo.toml`
- Create: `src/crates/jevalan-servers/src/lib.rs`
- Create: `src/crates/jevalan-servers/src/registro.rs`
- Modify: `Cargo.toml` (workspace: `members = ["src/crates/*"]` ya lo cubre; **no** hay que tocarlo)

**Interfaces:**
- Consumes: `jevalan_daemon::discovery::data_dir()` (ya existe, `src/crates/jevalan-daemon/src/discovery.rs:8`).
- Produces:
  - `pub struct Servidor { pub nombre, pub port, pub command, pub cwd: PathBuf, pub env: BTreeMap<String,String>, pub ready_ms: u64, pub log: PathBuf }`
  - `pub struct Registro { pub config: Option<PathBuf>, pub servers: BTreeMap<String, Servidor> }`
  - `pub fn leer(ruta: &Path) -> Result<Registro, String>`
  - `pub fn escribir(ruta: &Path, reg: &Registro) -> Result<(), String>`
  - `pub fn ruta_por_defecto() -> PathBuf` (`./servers.yaml`)
  - `pub fn dir_pids() -> Option<PathBuf>` (`%LOCALAPPDATA%\jevalan\servers`)

- [ ] **Step 1: Create the crate manifest**

```toml
[package]
name = "jevalan-servers"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
jevalan-daemon = { path = "../jevalan-daemon" }
serde = { version = "1", features = ["derive"] }
serde_yaml = "0.9"
```

`serde_yaml` ya lo usa `jevalan-daemon`, así que la versión está probada en el árbol. No se añade ninguna dependencia nueva.

- [ ] **Step 2: Write the failing test**

```rust
// src/crates/jevalan-servers/src/registro.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = r#"# Cómo levantar los servidores de modelos locales en esta máquina.
# La clave de cada servidor es el nombre del backend en la config del daemon.
config: 'config/lab/config.local.yaml'   # el fichero que edita la pantalla; se recuerda aquí
servers:
  kev:
    port: 8009
    command: 'G:\dev\jev\kev\serve.bat 0.8b'
    cwd: 'G:\dev\jev\kev'
    env: { HF_HUB_DISABLE_SYMLINKS: "1" }
    ready_ms: 180000
    log: 'kev-serve.log'
  laya:
    port: 8021
    command: 'G:\dev\jev\laya\serve.bat'
    cwd: 'G:\dev\jev\laya'
    ready_ms: 120000
    log: 'laya-serve.log'
"#;

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            // Cada prueba necesita su directorio: corren en paralelo y comparten `temp_dir()`.
            static SIGUIENTE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = SIGUIENTE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("jevalan-servers-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, nombre: &str, texto: &str) -> PathBuf {
            let ruta = self.0.join(nombre);
            std::fs::write(&ruta, texto).unwrap();
            ruta
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn el_registro_se_lee_con_su_config_y_sus_servidores() {
        let tmp = Tmp::new();
        let ruta = tmp.put("servers.yaml", EJEMPLO);
        let reg = leer(&ruta).unwrap();

        assert_eq!(reg.config.as_deref(), Some(Path::new("config/lab/config.local.yaml")));
        assert_eq!(reg.servers.len(), 2);
        let kev = &reg.servers["kev"];
        assert_eq!(kev.nombre, "kev");
        assert_eq!(kev.port, 8009);
        assert_eq!(kev.command, r"G:\dev\jev\kev\serve.bat 0.8b");
        assert_eq!(kev.cwd, Path::new(r"G:\dev\jev\kev"));
        assert_eq!(kev.env.get("HF_HUB_DISABLE_SYMLINKS").map(String::as_str), Some("1"));
        assert_eq!(kev.ready_ms, 180_000);
        // El `log` es relativo a `cwd`, y se resuelve al leerlo para que nadie tenga que acordarse.
        assert_eq!(kev.log, Path::new(r"G:\dev\jev\kev\kev-serve.log"));
    }

    #[test]
    fn un_registro_sin_config_deja_la_config_en_none() {
        let tmp = Tmp::new();
        let ruta = tmp.put("servers.yaml", "servers: {}\n");
        assert!(leer(&ruta).unwrap().config.is_none());
    }

    #[test]
    fn un_registro_imposible_se_rechaza_con_su_motivo() {
        let tmp = Tmp::new();
        // Sin puerto: es la única señal de vida que funciona con Kev y con Laya.
        let sin_puerto = tmp.put("a.yaml", "servers: { kev: { command: x, cwd: 'C:\\', ready_ms: 1, log: l } }\n");
        assert!(leer(&sin_puerto).unwrap_err().contains("port"), "{}", leer(&sin_puerto).unwrap_err());
        // Puerto cero o fuera de rango.
        let yaml = "servers: { kev: { port: 0, command: x, cwd: 'C:\\', ready_ms: 1, log: l } }\n";
        let puerto_malo = tmp.put("b.yaml", yaml);
        assert!(leer(&puerto_malo).is_err());
        // Sin `command` no hay nada que arrancar.
        let sin_orden = tmp.put("c.yaml", "servers: { kev: { port: 8009, cwd: 'C:\\', ready_ms: 1, log: l } }\n");
        assert!(leer(&sin_orden).unwrap_err().contains("command"), "{}", leer(&sin_orden).unwrap_err());
        // Y un fichero que no es YAML.
        let basura = tmp.put("d.yaml", "esto: [no es un registro");
        assert!(leer(&basura).is_err());
    }

    #[test]
    fn escribir_y_volver_a_leer_devuelve_lo_mismo() {
        let tmp = Tmp::new();
        let ruta = tmp.put("servers.yaml", EJEMPLO);
        let reg = leer(&ruta).unwrap();
        let otra = tmp.0.join("copia.yaml");
        escribir(&otra, &reg).unwrap();
        assert_eq!(leer(&otra).unwrap().servers, reg.servers);
        assert_eq!(leer(&otra).unwrap().config, reg.config);
    }
}
```

- [ ] **Step 3: Run test to verify it fails**

**Declara antes el módulo** (`pub mod registro;` en `lib.rs`), y corre:

Run: `$env:CARGO_TARGET_DIR = "$env:TEMP\jevalan-servers-target"; cargo test -p jevalan-servers`
Expected: FAIL de compilación con **17 errores**. No esperes `error[E0433]` sobre el módulo —ya está declarado—: lo que falta es su contenido, así que saldrán `cannot find function 'leer'`, `cannot find type 'Servidor'`, `cannot find function 'dir_pids'` y `cannot find function 'ruta_por_defecto'`.

**Trampa, y es la razón de declarar el módulo primero**: un `.rs` que ningún módulo declara **no da error**. Rust lo ignora, la suite dice `test result: ok. 0 passed; 0 failed` y **devuelve 0** — un verde falso que hace creer que los tests corrieron. Comprobado. Si al correr esto ves `0 passed`, no has visto el rojo: revisa que `lib.rs` declare el módulo.

- [ ] **Step 4: Write minimal implementation**

```rust
// src/crates/jevalan-servers/src/lib.rs
//! Servidores de modelos locales: qué existe, cómo se arranca y con qué config corre el daemon.
//! Lógica pura y sin UI: la TUI y el subcomando `jevalan servers` la usan por igual.

pub mod registro;

pub use registro::{Registro, Servidor, dir_pids, escribir, leer, ruta_por_defecto};
```

```rust
// src/crates/jevalan-servers/src/registro.rs
//! El registro `servers.yaml`: qué servidores existen en esta máquina y cómo se arrancan.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Un servidor de modelos local, tal como lo declara el registro. La clave del mapa es su nombre,
/// que es también el nombre del backend en la config del daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Servidor {
    /// El nombre: la clave bajo la que aparece. No viaja en el fichero, se rellena al leerlo.
    #[serde(skip)]
    pub nombre: String,
    /// Puerto donde escucha. Obligatorio: es la única señal de vida que sirve con Kev y con Laya.
    pub port: u16,
    /// Una línea de shell, ejecutada con `cmd /c`: así siguen valiendo los `serve.bat` que ya funcionan.
    pub command: String,
    /// Directorio de trabajo del proceso, y la base de `log` si es relativo.
    pub cwd: PathBuf,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Cuánto se le concede para cargar antes de darlo por perdido. Kev tarda uno o dos minutos.
    #[serde(default = "ready_por_defecto")]
    pub ready_ms: u64,
    /// Dónde van su stdout y su stderr. Relativo a `cwd`.
    pub log: PathBuf,
}

fn ready_por_defecto() -> u64 {
    120_000
}

/// El registro entero: la config del daemon que edita la pantalla, y los servidores.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    /// Ruta del fichero de config del daemon que la pantalla abre; se recuerda entre arranques.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<PathBuf>,
    #[serde(default)]
    pub servers: BTreeMap<String, Servidor>,
}

/// El registro que se lee del disco, con la forma cruda del fichero.
#[derive(Deserialize)]
struct Crudo {
    #[serde(default)]
    config: Option<PathBuf>,
    #[serde(default)]
    servers: BTreeMap<String, Servidor>,
}

/// Ruta del registro por defecto: `./servers.yaml`, junto a donde se ejecute jevalan.
pub fn ruta_por_defecto() -> PathBuf {
    PathBuf::from("./servers.yaml")
}

/// El directorio de datos donde viven los `.pid`: el mismo que ya usa `daemon.json`.
pub fn dir_pids() -> Option<PathBuf> {
    jevalan_daemon::discovery::data_dir().map(|d| d.join("servers"))
}

/// Lee el registro. Un fichero que no se entiende, o un servidor al que le falta lo indispensable,
/// se rechaza **con su motivo**: la pantalla ha de poder decirlo.
pub fn leer(ruta: &Path) -> Result<Registro, String> {
    let texto =
        std::fs::read_to_string(ruta).map_err(|e| format!("no se puede leer {}: {e}", ruta.display()))?;
    let crudo: Crudo =
        serde_yaml::from_str(&texto).map_err(|e| format!("YAML inválido en {}: {e}", ruta.display()))?;
    let mut servers = BTreeMap::new();
    for (nombre, mut s) in crudo.servers {
        if s.port == 0 {
            return Err(format!("el servidor «{nombre}» no declara un puerto válido"));
        }
        if s.command.trim().is_empty() {
            return Err(format!("el servidor «{nombre}» no declara command: no hay nada que arrancar"));
        }
        if s.cwd.as_os_str().is_empty() {
            return Err(format!("el servidor «{nombre}» no declara cwd"));
        }
        // El log es relativo a `cwd`; se resuelve aquí para que nadie tenga que acordarse.
        if s.log.is_relative() {
            s.log = s.cwd.join(&s.log);
        }
        s.nombre = nombre.clone();
        servers.insert(nombre, s);
    }
    Ok(Registro { config: crudo.config, servers })
}

/// Escribe el registro. No conserva comentarios: el registro lo genera jevalan, no se edita a mano.
pub fn escribir(ruta: &Path, reg: &Registro) -> Result<(), String> {
    let texto = serde_yaml::to_string(reg).map_err(|e| format!("no se puede serializar: {e}"))?;
    if let Some(dir) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    }
    std::fs::write(ruta, texto).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-servers`
Expected: PASS — `test result: ok. 4 passed; 0 failed`.

- [ ] **Step 6: Quality gates and commit**

```bash
cargo fmt --all
cargo clippy -p jevalan-servers --all-targets -- -D warnings
cargo test -p jevalan-servers
git add src/crates/jevalan-servers
git commit -m "feat(servers): el crate y el registro de servidores locales"
```

---

### Task 2: La sonda de puerto y el estado de un servidor

> **NOTA (2026-10-11, tras ejecutar y revisar la tarea 2).** El código de esta tarea **ya está en el
> árbol** y difiere del bloque de abajo en dos cosas que su revisión obligó, así que **no copies el
> `estado` que sigue: léelo del fichero** (`src/crates/jevalan-servers/src/proceso.rs`).
>
> 1. **`estado` es una función pura: lee y no escribe.** No borra el `.pid` caduco. Dos llamadas
>    seguidas dan lo mismo, que es lo que permite a `arrancar` y a la pantalla decidir con un solo
>    resultado. **La limpieza del `.pid` se muda a la tarea 3** (`parar`, y `arrancar` al
>    sobrescribirlo).
> 2. **`Listo` exige `.pid` nuestro y vivo.** Un puerto que contesta sin `.pid` nuestro es
>    `PuertoAjeno` **con el pid de quien lo ocupa**, que la tarea 2 averigua con `proceso_de_puerto`
>    (`netstat -ano -p TCP`). La spec §7 manda informar del ajeno, por encima del comentario de este
>    plan que justificaba lo contrario.
>
> Consecuencia para la tarea 3: `arrancar` no puede tratar «el puerto contesta» como «ya está
> arrancado» sin mirar de quién es, y es suya la responsabilidad de retirar un `.pid` caduco.

**Files:**
- Create: `src/crates/jevalan-servers/src/proceso.rs`
- Modify: `src/crates/jevalan-servers/src/lib.rs`

**Interfaces:**
- Consumes: `registro::{Servidor, dir_pids}`.
- Produces:
  - `pub enum Estado { Listo, Cargando, Caido, PuertoAjeno { pid: u32 }, SinArrancar }`
  - `pub fn puerto_contesta(port: u16) -> bool`
  - `pub fn pid_vivo(pid: u32) -> bool`
  - `pub fn pid_de(nombre: &str) -> Option<u32>`
  - `pub fn escribir_pid(nombre: &str, pid: u32) -> Result<(), String>`
  - `pub fn borrar_pid(nombre: &str)`
  - `pub fn estado(s: &Servidor) -> Estado`

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-servers/src/proceso.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::PathBuf;

    fn servidor(port: u16) -> Servidor {
        Servidor {
            nombre: "prueba".into(),
            port,
            command: "cmd /c rem nada".into(),
            cwd: PathBuf::from("."),
            env: Default::default(),
            ready_ms: 1_000,
            log: PathBuf::from("prueba.log"),
        }
    }

    /// Un puerto que nadie escucha: se pide uno al sistema y se suelta.
    fn puerto_libre() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        drop(l);
        p
    }

    #[test]
    fn la_sonda_distingue_un_puerto_escuchando_de_uno_cerrado() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let vivo = l.local_addr().unwrap().port();
        assert!(puerto_contesta(vivo), "un listener ha de contestar");
        let libre = puerto_libre();
        assert!(!puerto_contesta(libre), "y un puerto libre, no");
    }

    #[test]
    fn un_proceso_vivo_se_reconoce_y_uno_imposible_no() {
        assert!(pid_vivo(std::process::id()), "este mismo proceso está vivo");
        // Un pid que no puede existir en Windows: se rechaza el 0 y los enormes.
        assert!(!pid_vivo(0));
        assert!(!pid_vivo(u32::MAX));
    }

    #[test]
    fn el_estado_cuenta_las_cuatro_situaciones() {
        // Sin `.pid` y sin nadie en el puerto: no se ha arrancado.
        let libre = servidor(puerto_libre());
        assert_eq!(estado(&libre), Estado::SinArrancar);

        // Con el puerto contestando: listo, haya `.pid` o no.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let escuchando = servidor(l.local_addr().unwrap().port());
        assert_eq!(estado(&escuchando), Estado::Listo);

        // Con `.pid` vivo pero el puerto callado: está cargando.
        let nombre = format!("prueba-cargando-{}", std::process::id());
        escribir_pid(&nombre, std::process::id()).unwrap();
        let cargando = Servidor { nombre: nombre.clone(), ..servidor(puerto_libre()) };
        assert_eq!(estado(&cargando), Estado::Cargando);

        // Con `.pid` caduco: caído, y el fichero se limpia de paso.
        escribir_pid(&nombre, u32::MAX).unwrap();
        assert_eq!(estado(&cargando), Estado::Caido);
        assert!(pid_de(&nombre).is_none(), "el `.pid` caduco se limpia al detectarlo");
        borrar_pid(&nombre);
    }

    #[test]
    fn un_puerto_ocupado_por_otro_se_senala_como_ajeno() {
        // El puerto contesta, pero el `.pid` apunta a un proceso imposible: el puerto es de otro.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let nombre = format!("prueba-ajeno-{}", std::process::id());
        escribir_pid(&nombre, u32::MAX).unwrap();
        let s = Servidor { nombre: nombre.clone(), ..servidor(l.local_addr().unwrap().port()) };
        // Un `.pid` caduco con el puerto ocupado: no es nuestro, y se dice.
        assert!(matches!(estado(&s), Estado::PuertoAjeno { .. }), "{:?}", estado(&s));
        borrar_pid(&nombre);

        // Y si el `.pid` es de un proceso vivo, el puerto es nuestro: está listo.
        escribir_pid(&nombre, std::process::id()).unwrap();
        assert_eq!(estado(&s), Estado::Listo);
        borrar_pid(&nombre);
        let _ = l;
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-servers proceso`
Expected: FAIL de compilación — `use of undeclared crate or module 'proceso'` y `cannot find function 'estado'`.

**Declara el módulo en `lib.rs` antes de correr nada**: un `.rs` sin declarar no da error, la suite dice `0 passed` y devuelve 0 (véase la trampa de la tarea 1).

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-servers/src/proceso.rs
//! Arrancar, sondear y parar servidores locales. Sin UI: la pantalla solo pinta lo que sale de aquí.

use crate::registro::{Servidor, dir_pids};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// Lo que se puede decir de un servidor mirando su `.pid` y su puerto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Estado {
    /// El puerto contesta.
    Listo,
    /// Hay un proceso nuestro vivo, pero el puerto aún no contesta: está cargando.
    Cargando,
    /// Ni puerto ni proceso: se cayó, o nunca llegó a arrancar.
    Caido,
    /// Nadie del registro responde, pero el puerto está ocupado por otro proceso.
    PuertoAjeno { pid: u32 },
    /// No hay `.pid` y el puerto está libre.
    SinArrancar,
}

/// ¿Contesta alguien en `port`? Se sondea la vuelta local, con un plazo corto: no se toca la red.
pub fn puerto_contesta(port: u16) -> bool {
    // 127.0.0.1 y no `localhost`: el sondeo ha de ser local y no depender de la resolución de nombres.
    let dir = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&dir, Duration::from_millis(300)).is_ok()
}

/// ¿Existe el proceso `pid`? 0 no es un pid válido, y los enormes no existen.
pub fn pid_vivo(pid: u32) -> bool {
    if pid == 0 || pid == u32::MAX {
        return false;
    }
    #[cfg(windows)]
    {
        // `tasklist` es la vía sin dependencias nuevas; se filtra en Rust, no en el shell.
        let salida = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output();
        match salida {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
}

/// La ruta del `.pid` de un servidor nombrado.
fn ruta_pid(nombre: &str) -> Option<PathBuf> {
    dir_pids().map(|d| d.join(format!("{nombre}.pid")))
}

/// El pid anotado para `nombre`, si lo hay y el fichero se entiende.
pub fn pid_de(nombre: &str) -> Option<u32> {
    let texto = std::fs::read_to_string(ruta_pid(nombre)?).ok()?;
    texto.trim().parse().ok().filter(|p| *p != 0)
}

/// Anota el pid de un servidor.
pub fn escribir_pid(nombre: &str, pid: u32) -> Result<(), String> {
    let ruta = ruta_pid(nombre).ok_or("sin directorio de datos para los `.pid`")?;
    if let Some(dir) = ruta.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    }
    std::fs::write(&ruta, pid.to_string()).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))
}

/// Borra el `.pid` de un servidor; si ya no estaba, nada ocurre.
pub fn borrar_pid(nombre: &str) {
    if let Some(ruta) = ruta_pid(nombre) {
        let _ = std::fs::remove_file(ruta);
    }
}

/// El estado de un servidor: primero el puerto —es la señal que no engaña—, y después su `.pid`.
///
/// Un puerto que contesta es `Listo` salvo cuando tenemos un `.pid` y no es de un proceso vivo: en ese
/// caso quien ocupa el puerto es otro, y se dice. Es lo que evita mandar a la gente a mirar un puerto
/// que resulta estar ocupado por un programa ajeno.
pub fn estado(s: &Servidor) -> Estado {
    if puerto_contesta(s.port) {
        return match pid_de(&s.nombre) {
            Some(pid) if pid_vivo(pid) => Estado::Listo,
            Some(_) => {
                // El `.pid` es caduco y el puerto es de otro: se limpia y se señala.
                borrar_pid(&s.nombre);
                Estado::PuertoAjeno { pid: 0 }
            }
            // Sin `.pid` y contestando: funciona, aunque no sepamos quién lo arrancó. Es el caso de
            // `serve.bat` lanzado a mano, y negarlo sería mentir.
            None => Estado::Listo,
        };
    }
    match pid_de(&s.nombre) {
        Some(pid) if pid_vivo(pid) => Estado::Cargando,
        // Un `.pid` caduco se limpia aquí: si no, la pantalla mentiría en el siguiente tick.
        Some(_) => {
            borrar_pid(&s.nombre);
            Estado::Caido
        }
        None => Estado::SinArrancar,
    }
}
```

Nota: `PuertoAjeno { pid: 0 }` significa «el puerto está ocupado por otro y no sabemos cuál»; averiguar el pid ajeno pide `netstat`/`Get-NetTCPConnection` y no es necesario para decidir: la pantalla ya puede decir que **no** es nuestro y que no se va a tocar. Cuando llegue el momento de querer el pid, se añade una función aparte y se rellena aquí.

- [ ] **Step 4: Modify `lib.rs` to declare the module**

```rust
pub mod proceso;
pub mod registro;

pub use proceso::{Estado, borrar_pid, escribir_pid, estado, pid_de, pid_vivo, puerto_contesta};
pub use registro::{Registro, Servidor, dir_pids, escribir, leer, ruta_por_defecto};
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-servers`
Expected: PASS — `test result: ok. 8 passed; 0 failed`.

- [ ] **Step 6: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan-servers --all-targets -- -D warnings && cargo test -p jevalan-servers
git add src/crates/jevalan-servers
git commit -m "feat(servers): la sonda de puerto y el estado de un servidor"
```

---

### Task 3: Arrancar desacoplado, esperar y parar

**Files:**
- Modify: `src/crates/jevalan-servers/src/proceso.rs`
- Modify: `src/crates/jevalan-servers/src/lib.rs` (reexportar)

**Interfaces:**
- Consumes: `registro::Servidor`, `proceso::{estado, Estado, escribir_pid, borrar_pid, pid_de, pid_vivo, puerto_contesta}`.
- Produces:
  - `pub fn arrancar(s: &Servidor) -> Result<(), String>`
  - `pub fn esperar(s: &Servidor) -> Estado` (sondea hasta `ready_ms`)
  - `pub fn parar(s: &Servidor) -> Result<bool, String>` (`false` si ya no estaba; `Err` si el puerto es ajeno)
  - `pub fn cola_log(s: &Servidor, lineas: usize) -> Vec<String>`

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-servers/src/proceso.rs — dentro de `mod tests`
    /// Un servidor de verdad y efímero: un `cmd` que escucha en un puerto hasta que lo matan.
    fn servidor_que_escucha(nombre: &str, port: u16) -> Servidor {
        // `ping` mantiene el proceso vivo sin abrir puertos; la sonda se prueba con un listener aparte.
        Servidor {
            nombre: nombre.into(),
            port,
            command: "cmd /c ping -n 30 127.0.0.1".into(),
            cwd: std::env::temp_dir(),
            env: Default::default(),
            ready_ms: 5_000,
            log: std::env::temp_dir().join(format!("{nombre}.log")),
        }
    }

    #[test]
    fn arrancar_no_lanza_nada_si_el_puerto_ya_contesta() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let s = servidor_que_escucha("ya-vivo", l.local_addr().unwrap().port());
        // El puerto contesta: no se lanza y no se escribe `.pid`.
        assert!(arrancar(&s).is_ok());
        assert!(pid_de("ya-vivo").is_none(), "no se anota un pid que no hemos arrancado");
    }

    #[test]
    fn arrancar_anota_el_pid_y_parar_lo_mata() {
        let nombre = format!("arranca-{}", std::process::id());
        let s = servidor_que_escucha(&nombre, puerto_libre());
        arrancar(&s).expect("se lanza");
        let pid = pid_de(&nombre).expect("queda anotado");
        assert!(pid_vivo(pid), "y el proceso vive");

        assert!(parar(&s).unwrap(), "y se puede parar");
        assert!(pid_de(&nombre).is_none(), "el `.pid` se borra al parar");
        // Dar un momento al sistema para recolectar el proceso.
        std::thread::sleep(Duration::from_millis(500));
        assert!(!pid_vivo(pid), "y el proceso ya no está");
    }

    #[test]
    fn parar_no_toca_un_puerto_ajeno() {
        // El puerto lo ocupa un listener nuestro, pero el `.pid` no apunta a nada vivo.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let nombre = format!("ajeno-{}", std::process::id());
        escribir_pid(&nombre, u32::MAX).unwrap();
        let s = Servidor { nombre: nombre.clone(), ..servidor_que_escucha(&nombre, l.local_addr().unwrap().port()) };
        let r = parar(&s);
        assert!(r.is_err(), "ha de negarse y decir por qué: {r:?}");
        assert!(r.unwrap_err().contains("ajeno"), "y el motivo ha de ser que el puerto es de otro");
        borrar_pid(&nombre);
        let _ = l;
    }

    #[test]
    fn esperar_se_rinde_cuando_vence_el_plazo() {
        // Un puerto libre y un `ready_ms` corto: ha de devolver `Caido`/`SinArrancar` sin colgarse.
        let s = Servidor { ready_ms: 400, ..servidor_que_escucha("nunca", puerto_libre()) };
        let t0 = std::time::Instant::now();
        let e = esperar(&s);
        assert!(!matches!(e, Estado::Listo), "no puede estar listo: {e:?}");
        assert!(t0.elapsed() < Duration::from_secs(3), "y no puede colgarse");
    }

    #[test]
    fn la_cola_del_log_devuelve_las_ultimas_lineas() {
        let ruta = std::env::temp_dir().join(format!("cola-{}.log", std::process::id()));
        std::fs::write(&ruta, "una\ndos\ntres\ncuatro\n").unwrap();
        let s = Servidor { log: ruta.clone(), ..servidor_que_escucha("cola", puerto_libre()) };
        assert_eq!(cola_log(&s, 2), ["tres", "cuatro"]);
        let _ = std::fs::remove_file(&ruta);
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-servers proceso`
Expected: FAIL — `cannot find function 'arrancar'`, `'esperar'`, `'parar'`, `'cola_log'`.

**Y otra vez**: el módulo ya está declarado (tarea 2); si la suite dice `0 passed`, no has visto el rojo.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-servers/src/proceso.rs — añadir al final, antes de `mod tests`
/// Lanza el servidor **desacoplado**, de modo que sobreviva al cierre de jevalan.
///
/// Si el puerto ya contesta no lanza nada: no se pisa un servidor que funciona. El proceso se crea
/// sin consola y con su salida añadida al `log` del registro.
pub fn arrancar(s: &Servidor) -> Result<(), String> {
    if puerto_contesta(s.port) {
        return Ok(());
    }
    if !s.cwd.is_dir() {
        return Err(format!("el cwd del servidor «{}» no existe: {}", s.nombre, s.cwd.display()));
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&s.log)
        .map_err(|e| format!("no se puede abrir {}: {e}", s.log.display()))?;
    let log_err = log.try_clone().map_err(|e| format!("no se puede duplicar el log: {e}"))?;

    let mut cmd = std::process::Command::new("cmd");
    cmd.arg("/c").arg(&s.command).current_dir(&s.cwd).stdout(log).stderr(log_err);
    for (k, v) in &s.env {
        cmd.env(k, v);
    }
    // Sin consola: si jevalan muere, el servidor no muere con su ventana.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    let hijo = cmd.spawn().map_err(|e| format!("no se puede lanzar «{}»: {e}", s.command))?;
    escribir_pid(&s.nombre, hijo.id())
}

/// Sondea el puerto hasta `s.ready_ms`, informando del estado. Es lo que hace visible que Kev tarda
/// uno o dos minutos: devuelve el estado, no un timeout ciego.
pub fn esperar(s: &Servidor) -> Estado {
    let limite = std::time::Instant::now() + Duration::from_millis(s.ready_ms);
    loop {
        if puerto_contesta(s.port) {
            return Estado::Listo;
        }
        // Si el proceso ya no está, no hay nada que esperar.
        match pid_de(&s.nombre) {
            Some(pid) if !pid_vivo(pid) => {
                borrar_pid(&s.nombre);
                return Estado::Caido;
            }
            _ => {}
        }
        if std::time::Instant::now() >= limite {
            return estado(s);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Mata el proceso anotado en el `.pid`. **Nunca** mata «lo que ocupe el puerto»: si el puerto lo
/// ocupa un proceso ajeno, se informa y no se toca. Devuelve `false` si ya no estaba.
pub fn parar(s: &Servidor) -> Result<bool, String> {
    let Some(pid) = pid_de(&s.nombre) else {
        // Sin `.pid`: si el puerto contesta, es de otro, y eso no se toca.
        if puerto_contesta(s.port) {
            return Err(format!("el puerto {} lo ocupa un proceso ajeno: no se toca", s.port));
        }
        return Ok(false);
    };
    if !pid_vivo(pid) {
        // Caduco: se retira aquí, porque `estado` es puro y no escribe (tarea 2). Y si el puerto lo
        // ocupa otro, se dice: es más útil que un «ok» sobre un fichero que ya no vale.
        ajeno_si_contesta(s)?;
        borrar_pid(&s.nombre);
        return Ok(false);
    }
    // Vivo, pero puede que el puerto no sea suyo (o que el sistema le haya reasignado el pid): el
    // `.pid` es justo lo que está en duda, así que se pregunta **quién escucha de verdad**.
    ajeno_si_contesta(s)?;
    matar(pid)?;
    borrar_pid(&s.nombre);
    Ok(true)
}

/// Si el puerto lo ocupa un proceso que **no** es el nuestro, lo dice y no deja seguir.
///
/// Se pregunta a `proceso_de_puerto` —quien escucha de verdad— y no al `.pid`, que es lo que está en
/// duda. Un guardián que comparase `pid` con `pid_de(...).unwrap_or(pid)` no podría ser nunca
/// verdadero: cuando no hay `.pid` devolvería el mismo `pid`. Ese fue un defecto de este plan.
fn ajeno_si_contesta(s: &Servidor) -> Result<(), String> {
    if !puerto_contesta(s.port) {
        return Ok(());
    }
    let nuestro = pid_de(&s.nombre);
    let dueno = proceso_de_puerto(s.port);
    if dueno.is_some() && dueno != nuestro {
        return Err(format!("el puerto {} lo ocupa un proceso ajeno: no se toca", s.port));
    }
    Ok(())
}

/// Mata un proceso por su pid, con `taskkill` en Windows y `kill` en el resto.
fn matar(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    let salida = std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
    #[cfg(not(windows))]
    let salida = std::process::Command::new("kill").args(["-9", &pid.to_string()]).output();
    match salida {
        // `taskkill` devuelve 128 si el proceso ya no estaba: eso no es un fallo para nosotros.
        Ok(o) if o.status.success() || o.status.code() == Some(128) => Ok(()),
        Ok(o) => Err(format!("no se pudo matar el proceso {pid}: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("no se pudo matar el proceso {pid}: {e}")),
    }
}

/// Las últimas `lineas` del log del servidor; vacío si no hay log todavía.
pub fn cola_log(s: &Servidor, lineas: usize) -> Vec<String> {
    let Ok(texto) = std::fs::read_to_string(&s.log) else { return Vec::new() };
    let todas: Vec<&str> = texto.lines().collect();
    todas[todas.len().saturating_sub(lineas)..].iter().map(|l| (*l).to_string()).collect()
}
```

- [ ] **Step 4: Reexport in `lib.rs`**

```rust
pub use proceso::{
    Estado, arrancar, borrar_pid, cola_log, escribir_pid, esperar, estado, parar, pid_de, pid_vivo,
    proceso_de_puerto, puerto_contesta,
};
```

`proceso_de_puerto` lo añadió la tarea 2 al arreglar su revisión: sin él, `ajeno_si_contesta` no tiene
con qué saber quién escucha.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-servers`
Expected: PASS — `test result: ok. 13 passed; 0 failed`. Las pruebas de proceso tardan unos segundos (lanzan un `cmd` real); es esperado.

- [ ] **Step 6: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan-servers --all-targets -- -D warnings && cargo test -p jevalan-servers
git add src/crates/jevalan-servers
git commit -m "feat(servers): arrancar desacoplado, esperar el puerto y parar sin tocar lo ajeno"
```

---

### Task 4: El borrador de la config del daemon (validar y parchear)

**Files:**
- Create: `src/crates/jevalan-servers/src/borrador.rs`
- Modify: `src/crates/jevalan-servers/src/lib.rs`

**Interfaces:**
- Consumes: `jevalan_daemon::config::{Config, load}` (ya existen), `src/crates/jevalan-edit/src/patch.rs` **como referencia de enfoque, no como dependencia** (no se añade `jevalan-edit` a este crate).
- Produces:
  - `pub struct Cambio { pub backend: String, pub clave: String, pub valor: String }`
  - `pub fn validar(texto: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String>`
  - `pub fn parchear(texto: &str, cambios: &[Cambio]) -> Result<String, String>`

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-servers/src/borrador.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;

    /// Un trozo de `config/lab/config.local.yaml`, con sus comentarios y sus mapas en línea.
    const CONFIG: &str = r#"# Configuración local de jevalan: Kev y Laya.
server:
  addr: 127.0.0.1:8080
backends:
  kev:  { url: 'http://127.0.0.1:8009', timeout_ms: 120000 }   # el clasificador de casa
  laya: { url: 'http://127.0.0.1:8021', timeout_ms: 120000 }
  # un comentario suelto que ha de sobrevivir
  ollama: { url: 'http://localhost:11434', timeout_ms: 5000 }
default_backend: kev
flows_dir: ./flows
"#;

    fn env_de(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn validar_usa_las_reglas_del_daemon_y_no_una_copia() {
        assert!(validar(CONFIG, &env_de).is_ok(), "esta config es buena");
        // Un campo que el daemon no conoce: `deny_unknown_fields` ha de rechazarlo.
        let sobra = CONFIG.replace("default_backend: kev", "default_backend: kev\ninventado: 1");
        let error = validar(&sobra, &env_de).unwrap_err();
        assert!(error.contains("inventado"), "el mensaje ha de nombrar el campo: {error}");
        // Un default_backend que no está entre los backends.
        let mal_default = CONFIG.replace("default_backend: kev", "default_backend: nadie");
        assert!(validar(&mal_default, &env_de).unwrap_err().contains("nadie"));
    }

    #[test]
    fn parchear_cambia_solo_el_valor_y_conserva_los_comentarios() {
        let cambios = [Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() }];
        let nuevo = parchear(CONFIG, &cambios).unwrap();
        assert!(nuevo.contains("timeout_ms: 60000"), "{nuevo}");
        assert!(nuevo.contains("# el clasificador de casa"), "el comentario de la línea sobrevive: {nuevo}");
        assert!(nuevo.contains("# un comentario suelto que ha de sobrevivir"), "y el suelto también: {nuevo}");
        assert!(nuevo.contains("laya: { url: 'http://127.0.0.1:8021', timeout_ms: 120000 }"), "y laya no se toca");
        // Y lo parcheado ha de seguir validando.
        assert!(validar(&nuevo, &env_de).is_ok());
    }

    #[test]
    fn parchear_se_niega_con_un_backend_que_no_existe() {
        let cambios = [Cambio { backend: "nadie".into(), clave: "timeout_ms".into(), valor: "1".into() }];
        let error = parchear(CONFIG, &cambios).unwrap_err();
        assert!(error.contains("nadie"), "{error}");
    }

    #[test]
    fn parchear_se_niega_antes_que_perder_comentarios() {
        // Un backend en bloque, no en línea: no se reconoce, y se ha de negar en vez de reescribirlo.
        let en_bloque = r#"backends:
  kev:
    url: 'http://127.0.0.1:8009'   # en bloque, no en línea
    timeout_ms: 120000
default_backend: kev
"#;
        let cambios = [Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() }];
        let error = parchear(en_bloque, &cambios).unwrap_err();
        assert!(error.contains("kev"), "ha de decir qué entrada no reconoce: {error}");
        // Y no ha devuelto texto: no hay forma de escribir la config sin comentarios por accidente.
        assert!(error.contains("bloque") || error.contains("reconoce"), "{error}");
    }

    #[test]
    fn parchear_la_url_es_un_cambio_mas() {
        let cambios = [Cambio { backend: "laya".into(), clave: "url".into(), valor: "http://127.0.0.1:9000".into() }];
        let nuevo = parchear(CONFIG, &cambios).unwrap();
        assert!(nuevo.contains("http://127.0.0.1:9000"), "{nuevo}");
        assert!(nuevo.contains("kev:  { url: 'http://127.0.0.1:8009'"), "kev sigue igual: {nuevo}");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-servers borrador`
Expected: FAIL — `use of undeclared crate or module 'borrador'`.

**Declara `pub mod borrador;` en `lib.rs` antes de correr**: si no, la suite dirá `0 passed` y devolverá 0, que es el verde falso (véase la tarea 1).

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-servers/src/borrador.rs
//! El borrador de la config del daemon: se edita el **texto**, no se reserializa.
//!
//! `serde_yaml` no conserva comentarios y `config/lab/config.local.yaml` está comentado, así que la pantalla
//! parchea el texto por líneas. La validación, en cambio, es la del daemon: `config::load`.

use jevalan_daemon::config::{Config, load};
use std::path::Path;

/// Un valor a reescribir dentro del bloque `backends:`. Solo valores: nunca se añaden ni se quitan
/// backends desde la pantalla, porque eso cambia el conjunto y no un valor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cambio {
    pub backend: String,
    pub clave: String,
    pub valor: String,
}

/// Valida un texto de config con **las reglas del daemon**, sin escribir nada en disco.
///
/// `config::load` toma una ruta, así que el texto se deja en un fichero temporal y se lee de ahí: es
/// la única forma de que la autoridad sea el propio daemon y no una copia de sus reglas.
pub fn validar(texto: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String> {
    let dir = std::env::temp_dir().join(format!("jevalan-borrador-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    let ruta = dir.join("config.yaml");
    std::fs::write(&ruta, texto).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))?;
    let resultado = load(Some(Path::new(&ruta)), env);
    let _ = std::fs::remove_file(&ruta);
    resultado
}
```

Y el parcheo, que trabaja sobre las líneas del bloque `backends:`:

```rust
// src/crates/jevalan-servers/src/borrador.rs — a continuación
/// Reescribe los valores pedidos dentro del bloque `backends:`, conservando comentarios y orden.
///
/// Se reconocen las entradas **en línea** (`kev: { url: …, timeout_ms: … }`), que es como están hoy
/// en `config/lab/config.local.yaml`. Una entrada en bloque, con anclas o con `<<:` no se reconoce: en ese
/// caso se **niega** con un mensaje explícito en vez de reescribir el fichero perdiendo comentarios.
pub fn parchear(texto: &str, cambios: &[Cambio]) -> Result<String, String> {
    let mut lineas: Vec<String> = texto.lines().map(str::to_string).collect();
    let (inicio, fin) = bloque_backends(&lineas)?;
    for cambio in cambios {
        let mut hecho = false;
        for linea in lineas.iter_mut().take(fin).skip(inicio) {
            if let Some(nueva) = reescribir(linea, cambio)? {
                *linea = nueva;
                hecho = true;
                break;
            }
        }
        if !hecho {
            return Err(format!(
                "no se reconoce la entrada del backend «{}»: ha de estar en línea, como `{}: {{ url: …, {}: … }}`",
                cambio.backend, cambio.backend, cambio.clave
            ));
        }
    }
    // Se conserva el final de línea del fichero original.
    let cr = if texto.contains("\r\n") { "\r\n" } else { "\n" };
    let mut salida = lineas.join(cr);
    if texto.ends_with('\n') {
        salida.push_str(cr);
    }
    Ok(salida)
}

/// Los límites del bloque `backends:`: desde su línea hasta la primera que no esté indentada más.
fn bloque_backends(lineas: &[String]) -> Result<(usize, usize), String> {
    let Some(cabeza) =
        lineas.iter().position(|l| l.trim_end() == "backends:" || l.starts_with("backends: {"))
    else {
        return Err("la config no declara un bloque `backends:`".into());
    };
    if lineas[cabeza].trim() != "backends:" {
        return Err("el bloque `backends:` ha de ser un mapa en varias líneas para poder parchearlo".into());
    }
    let fin = lineas[cabeza + 1..]
        .iter()
        .position(|l| !l.trim().is_empty() && !l.starts_with(' ') && !l.starts_with('\t'))
        .map_or(lineas.len(), |i| cabeza + 1 + i);
    Ok((cabeza + 1, fin))
}

/// Si `linea` declara `cambio.backend` en línea, devuelve la línea con su `clave` reescrita.
fn reescribir(linea: &str, cambio: &Cambio) -> Result<Option<String>, String> {
    let recortada = linea.trim_start();
    let Some(resto) = recortada.strip_prefix(&format!("{}:", cambio.backend)) else {
        return Ok(None);
    };
    // Ha de ser una entrada en línea; si no hay llaves, es un mapa en bloque y no se toca.
    let (Some(abre), Some(cierra)) = (resto.find('{'), resto.rfind('}')) else {
        return Err(format!(
            "la entrada del backend «{}» no está en línea: no se parchea para no perder comentarios",
            cambio.backend
        ));
    };
    let dentro = &resto[abre + 1..cierra];
    let mut partes: Vec<String> = Vec::new();
    let mut encontrado = false;
    for trozo in dentro.split(',') {
        let trozo = trozo.trim();
        match trozo.split_once(':') {
            Some((clave, valor)) if clave.trim() == cambio.clave => {
                partes.push(format!("{}: {}", cambio.clave, cambio.valor));
                encontrado = true;
            }
            _ => partes.push(trozo.to_string()),
        }
    }
    if !encontrado {
        return Err(format!("el backend «{}» no declara la clave «{}»", cambio.backend, cambio.clave));
    }
    let sangria = &linea[..linea.len() - recortada.len()];
    // El comentario que hubiera tras la llave se conserva tal cual.
    let cola = &resto[cierra + 1..];
    Ok(Some(format!("{sangria}{}: {{ {} }}{cola}", cambio.backend, partes.join(", "))))
}
```

- [ ] **Step 4: Reexport in `lib.rs`**

```rust
pub mod borrador;
pub mod proceso;
pub mod registro;

pub use borrador::{Cambio, parchear, validar};
pub use proceso::{
    Estado, arrancar, borrar_pid, cola_log, escribir_pid, esperar, estado, parar, pid_de, pid_vivo, puerto_contesta,
};
pub use registro::{Registro, Servidor, dir_pids, escribir, leer, ruta_por_defecto};
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-servers`
Expected: PASS — `test result: ok. 18 passed; 0 failed`.

- [ ] **Step 6: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan-servers --all-targets -- -D warnings && cargo test -p jevalan-servers
git add src/crates/jevalan-servers
git commit -m "feat(servers): el borrador de la config del daemon, con la validacion del propio daemon"
```

---

### Task 5: El subcomando `jevalan servers` y su tabla de estado

**Files:**
- Create: `src/crates/jevalan/src/servers.rs`
- Modify: `src/crates/jevalan/src/main.rs` (el `mod`, la variante `Cmd::Servers` y su despacho)
- Modify: `src/crates/jevalan/Cargo.toml` (dependencia de `jevalan-servers`)

**Interfaces:**
- Consumes: `jevalan_servers::{Registro, Servidor, Estado, leer, estado, arrancar, esperar, parar, cola_log, ruta_por_defecto}`; `jevalan_daemon::config::{Config, load}`.
- Produces: `jevalan servers {status,up <n>,down <n>,log <n>}` con `--servers <ruta>`, y en `src/crates/jevalan/src/servers.rs`:
  - `pub struct Linea { pub servidor: String, pub puerto: u16, pub estado: Estado, pub backend: Option<String>, pub url: Option<String>, pub aviso: Option<String> }`
  - `pub fn lineas(cfg: Option<&Config>, reg: &Registro, sondear: &dyn Fn(&Servidor) -> Estado) -> Vec<Linea>`
  - `pub fn tabla(ls: &[Linea]) -> String`

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan/src/servers.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_servers::Servidor;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn servidor(nombre: &str, port: u16) -> Servidor {
        Servidor {
            nombre: nombre.into(),
            port,
            command: "cmd /c rem".into(),
            cwd: PathBuf::from("."),
            env: BTreeMap::new(),
            ready_ms: 1_000,
            log: PathBuf::from("x.log"),
        }
    }

    fn registro(pares: &[(&str, u16)]) -> Registro {
        Registro {
            config: Some(PathBuf::from("config/lab/config.local.yaml")),
            servers: pares.iter().map(|(n, p)| ((*n).to_string(), servidor(n, *p))).collect(),
        }
    }

    fn cfg(yaml: &str) -> Config {
        let dir = std::env::temp_dir().join(format!("jevalan-servers-cmd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join(format!("c-{}.yaml", registro(&[]).servers.len()));
        std::fs::write(&ruta, yaml).unwrap();
        let c = jevalan_daemon::config::load(Some(&ruta), &|_| None).unwrap();
        let _ = std::fs::remove_file(&ruta);
        c
    }

    const CONFIG: &str = r#"server: { addr: '127.0.0.1:8080' }
backends:
  kev:    { url: 'http://127.0.0.1:8009' }
  laya:   { url: 'http://127.0.0.1:8021' }
  ollama: { url: 'http://localhost:11434' }
default_backend: kev
"#;

    #[test]
    fn la_tabla_cruza_el_registro_con_los_backends_del_daemon() {
        let reg = registro(&[("kev", 8009), ("laya", 8021)]);
        let config = cfg(CONFIG);
        // Kev listo, Laya cargando, y `ollama` no está en el registro.
        let sondeo = |s: &Servidor| {
            if s.nombre == "kev" {
                Estado::Listo
            } else {
                Estado::Cargando
            }
        };
        let ls = lineas(Some(&config), &reg, &sondeo);
        let t = tabla(&ls);
        assert!(t.contains("kev") && t.contains(":8009") && t.contains("listo"), "{t}");
        assert!(t.contains("laya") && t.contains("cargando"), "{t}");
        // El backend sin servidor en el registro se señala, con su motivo.
        assert!(t.contains("ollama"), "ha de salir aunque no esté en el registro: {t}");
        assert!(t.contains("sin servidor en el registro"), "{t}");
    }

    #[test]
    fn un_servidor_cuyo_backend_no_existe_se_senala() {
        let reg = registro(&[("fantasma", 9000)]);
        let config = cfg(CONFIG);
        let ls = lineas(Some(&config), &reg, &|_| Estado::Listo);
        let t = tabla(&ls);
        assert!(t.contains("fantasma"), "{t}");
        assert!(t.contains("no figura en la config"), "ha de decir por qué no cruza: {t}");
    }

    #[test]
    fn el_servidor_vivo_en_un_puerto_que_no_es_el_del_backend_se_senala() {
        // El registro dice 8009 y el backend dice 8009: cruza. Si el registro dijera otro puerto, no.
        let reg = registro(&[("kev", 9999)]);
        let config = cfg(CONFIG);
        let t = tabla(&lineas(Some(&config), &reg, &|_| Estado::Listo));
        assert!(t.contains("el backend apunta a :8009"), "ha de señalar el desajuste de puerto: {t}");
    }

    #[test]
    fn sin_config_del_daemon_la_tabla_solo_lista_el_registro() {
        let reg = registro(&[("kev", 8009)]);
        let t = tabla(&lineas(None, &reg, &|_| Estado::SinArrancar));
        assert!(t.contains("kev") && t.contains("sin arrancar"), "{t}");
        assert!(!t.contains("ollama"), "sin config no hay backends que cruzar: {t}");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan servers`
Expected: FAIL de compilación — `cannot find function 'lineas'` / `'tabla'`, y `unresolved import jevalan_servers` si el `Cargo.toml` aún no declara la dependencia.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan/src/servers.rs
//! `jevalan servers`: qué servidores locales existen, si están vivos y con qué config corre el daemon.

use jevalan_daemon::config::Config;
use jevalan_servers::{Estado, Registro, Servidor};
use std::path::Path;

/// Una fila de la tabla: un servidor del registro cruzado con el backend del daemon que le toca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linea {
    pub servidor: String,
    pub puerto: u16,
    pub estado: Estado,
    /// El backend del daemon que le corresponde, si lo hay.
    pub backend: Option<String>,
    /// La url que ese backend declara, si la hay.
    pub url: Option<String>,
    /// Lo que no cruza, dicho en una línea: puerto distinto, backend ausente, servidor ausente.
    pub aviso: Option<String>,
}

/// Cruza el registro con los backends del daemon. `sondear` se inyecta para poder probarlo sin
/// procesos ni puertos: en producción es `jevalan_servers::estado`.
pub fn lineas(cfg: Option<&Config>, reg: &Registro, sondear: &dyn Fn(&Servidor) -> Estado) -> Vec<Linea> {
    let mut ls: Vec<Linea> = Vec::new();
    // Los del registro, por orden de nombre.
    for (nombre, s) in &reg.servers {
        let backend = cfg.and_then(|c| c.backends.get(nombre));
        let url = backend.map(|b| b.url.clone());
        let aviso = match (backend, url.as_deref()) {
            (None, _) => Some(format!("«{nombre}» no figura en la config del daemon")),
            (Some(_), Some(u)) => match puerto_de(u) {
                Some(p) if p == s.port => None,
                Some(p) => Some(format!("el backend apunta a :{p} y el registro dice :{}", s.port)),
                None => Some(format!("la url del backend no declara puerto: {u}")),
            },
        };
        ls.push(Linea {
            servidor: nombre.clone(),
            puerto: s.port,
            estado: sondear(s),
            backend: backend.map(|_| nombre.clone()),
            url,
            aviso,
        });
    }
    // Y los backends que **no** tienen servidor en el registro: es el caso de `ollama`, y es
    // exactamente la pregunta «¿por qué aparece en la topología sin conectar?».
    if let Some(c) = cfg {
        for (nombre, b) in &c.backends {
            if reg.servers.contains_key(nombre) {
                continue;
            }
            ls.push(Linea {
                servidor: nombre.clone(),
                puerto: puerto_de(&b.url).unwrap_or(0),
                estado: Estado::SinArrancar,
                backend: Some(nombre.clone()),
                url: Some(b.url.clone()),
                aviso: Some("sin servidor en el registro: no hay forma de arrancarlo desde aquí".into()),
            });
        }
    }
    ls
}

/// El puerto de una url `http(s)://host:puerto`, si lo declara.
fn puerto_de(url: &str) -> Option<u16> {
    let resto = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let autoridad = resto.split(['/', '?']).next()?;
    autoridad.rsplit_once(':').and_then(|(_, p)| p.parse().ok())
}

/// La tabla que se imprime: una línea por servidor, con lo que no cruza detrás.
pub fn tabla(ls: &[Linea]) -> String {
    let mut out = String::new();
    for l in ls {
        let estado = match &l.estado {
            Estado::Listo => "listo".to_string(),
            Estado::Cargando => "cargando".to_string(),
            Estado::Caido => "caído".to_string(),
            Estado::PuertoAjeno { pid } => format!("puerto ajeno (pid {pid})"),
            Estado::SinArrancar => "sin arrancar".to_string(),
        };
        let puerto = if l.puerto == 0 { String::new() } else { format!(":{}", l.puerto) };
        let cruce = match (&l.backend, &l.url) {
            (Some(b), Some(u)) => format!("backend «{b}» → {u}  ✔"),
            _ => "✖".to_string(),
        };
        out.push_str(&format!("{:<8} {:<6} {:<9} {cruce}", l.servidor, puerto, estado));
        if let Some(a) = &l.aviso {
            out.push_str(&format!("  ✖ {a}"));
        }
        out.push('\n');
    }
    out
}

/// La ruta del registro: la que se pase, o `./servers.yaml`.
pub fn ruta(servers: &Option<std::path::PathBuf>) -> std::path::PathBuf {
    servers.clone().unwrap_or_else(jevalan_servers::ruta_por_defecto)
}

/// El estado de todos: lee el registro, carga la config del daemon si se puede, y pinta la tabla.
pub fn status(servers: &Option<std::path::PathBuf>) -> Result<String, String> {
    let reg = jevalan_servers::leer(&ruta(servers))?;
    let cfg = match &reg.config {
        Some(p) => jevalan_daemon::config::load(Some(Path::new(p)), &|k| std::env::var(k).ok()).ok(),
        None => None,
    };
    Ok(tabla(&lineas(cfg.as_ref(), &reg, &jevalan_servers::estado)))
}
```

**Y `status` limpia el `.pid` caduco que encuentra**, que es lo que pide la spec §7 («`status` lo detecta
y lo limpia»). `estado` es una función pura y no escribe (tarea 2), así que la limpieza es de quien
mira: aquí, al informar.

```rust
// src/crates/jevalan/src/servers.rs — en `lineas`, o justo después de calcular cada estado
// Un `.pid` que apunta a un proceso muerto no sirve para nada y confunde al siguiente `arrancar`:
// se retira al informarlo. Solo el caduco: el de un proceso vivo se respeta.
if matches!(estado, Estado::Caido) {
    jevalan_servers::borrar_pid(nombre);
}
```

- [ ] **Step 4: Wire the subcommand in `main.rs`**

```rust
// src/crates/jevalan/src/main.rs — con los demás `mod`
mod servers;
```

```rust
// src/crates/jevalan/src/main.rs — en `enum Cmd`, tras `Edit`
    /// Servidores de modelos locales: verlos, arrancarlos, pararlos y leer su log.
    Servers {
        #[command(subcommand)]
        accion: ServersAccion,
    },
```

```rust
// src/crates/jevalan/src/main.rs — el enum de acciones, junto a los demás
#[derive(Subcommand)]
enum ServersAccion {
    /// Qué servidores existen, si están vivos y con qué config corre el daemon.
    Status,
    /// Arranca un servidor y espera a que su puerto conteste.
    Up { nombre: String },
    /// Para un servidor, por el pid que jevalan anotó al arrancarlo.
    Down { nombre: String },
    /// Las últimas líneas del log de un servidor.
    Log {
        nombre: String,
        #[arg(long, default_value_t = 30)]
        lineas: usize,
    },
}
```

```rust
// src/crates/jevalan/src/main.rs — el despacho, junto a los demás `Cmd::`
        Cmd::Servers { accion } => servers::ejecutar(accion, &servers_ruta),
```

El campo `--servers <ruta>` se añade **global** (con `#[arg(long, global = true)]` en la estructura raíz) para no repetirlo en cada subcomando:

```rust
// src/crates/jevalan/src/main.rs — en la estructura raíz de clap
    /// Registro de servidores locales; por defecto, `./servers.yaml`.
    #[arg(long, global = true)]
    servers_ruta: Option<std::path::PathBuf>,
```

Y la función que ejecuta cada acción, en `src/crates/jevalan/src/servers.rs`:

```rust
// src/crates/jevalan/src/servers.rs — al final
use crate::ServersAccion;

/// Ejecuta una acción del subcomando y devuelve el código de salida.
pub fn ejecutar(accion: ServersAccion, servers: &Option<std::path::PathBuf>) -> std::process::ExitCode {
    match accion {
        ServersAccion::Status => match status(servers) {
            Ok(t) => {
                print!("{t}");
                std::process::ExitCode::SUCCESS
            }
            Err(e) => fallo(&e),
        },
        ServersAccion::Up { nombre } => {
            let reg = match leer_o_fallo(servers) {
                Ok(r) => r,
                Err(c) => return c,
            };
            let Some(s) = reg.servers.get(&nombre)
            else {
                return fallo(&format!("no hay servidor «{nombre}» en el registro"));
            };
            if let Err(e) = jevalan_servers::arrancar(s) {
                return fallo(&e);
            }
            println!("{nombre}: lanzado; esperando a :{}", s.port);
            match jevalan_servers::esperar(s) {
                Estado::Listo => {
                    println!("{nombre}: listo en :{}", s.port);
                    std::process::ExitCode::SUCCESS
                }
                otro => {
                    // Murió antes de tiempo: la cola del log es lo que explica por qué.
                    eprintln!("{nombre}: no llegó a contestar ({otro:?}); últimas líneas de {}:", s.log.display());
                    for l in jevalan_servers::cola_log(s, 15) {
                        eprintln!("  {l}");
                    }
                    std::process::ExitCode::FAILURE
                }
            }
        }
        ServersAccion::Down { nombre } => {
            let reg = match leer_o_fallo(servers) {
                Ok(r) => r,
                Err(c) => return c,
            };
            let Some(s) = reg.servers.get(&nombre)
            else {
                return fallo(&format!("no hay servidor «{nombre}» en el registro"));
            };
            match jevalan_servers::parar(s) {
                Ok(true) => {
                    println!("{nombre}: parado");
                    std::process::ExitCode::SUCCESS
                }
                Ok(false) => {
                    println!("{nombre}: no estaba corriendo");
                    std::process::ExitCode::SUCCESS
                }
                Err(e) => fallo(&e),
            }
        }
        ServersAccion::Log { nombre, lineas } => match leer_o_fallo(servers) {
            Err(c) => c,
            Ok(reg) => match reg.servers.get(&nombre) {
                None => fallo(&format!("no hay servidor «{nombre}» en el registro")),
                Some(s) => {
                    for l in jevalan_servers::cola_log(s, lineas) {
                        println!("{l}");
                    }
                    std::process::ExitCode::SUCCESS
                }
            },
        },
    }
}

fn leer_o_fallo(servers: &Option<std::path::PathBuf>) -> Result<Registro, std::process::ExitCode> {
    jevalan_servers::leer(&ruta(servers)).map_err(|e| fallo(&e))
}

fn fallo(msg: &str) -> std::process::ExitCode {
    eprintln!("error: {msg}");
    std::process::ExitCode::FAILURE
}
```

`ServersAccion` ha de ser `pub` para que `servers.rs` lo use: `pub enum ServersAccion`.

- [ ] **Step 5: Add the dependency to `src/crates/jevalan/Cargo.toml`**

```toml
jevalan-servers = { path = "../jevalan-servers" }
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test -p jevalan servers`
Expected: PASS — `test result: ok. 4 passed; 0 failed` (los cuatro de `servers::tests`), y sigue verde el resto de `-p jevalan`.

Y la prueba manual de que la ayuda está bien formada:

Run: `cargo run -p jevalan -- servers --help`
Expected: lista `status`, `up`, `down` y `log`, y acepta `--servers`.

- [ ] **Step 7: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan --all-targets -- -D warnings && cargo test -p jevalan
git add src/crates/jevalan/src/servers.rs src/crates/jevalan/src/main.rs src/crates/jevalan/Cargo.toml Cargo.lock
git commit -m "feat(servers): el subcomando jevalan servers, con su tabla de estado"
```

---

### Task 6: `daemon.json` publica su fichero de config

**Files:**
- Modify: `src/crates/jevalan-daemon/src/discovery.rs`
- Modify: `src/crates/jevalan-daemon/src/config.rs` (un campo nuevo en `Config`, relleno en `load`)
- Modify: `src/crates/jevalan-daemon/src/lib.rs:105` (la llamada a `discovery::write`)
- Modify: `src/crates/jevalan-daemon/src/{flows.rs,mock.rs}` y `src/crates/jevalan-lab/src/lab.rs` (los literales `Config { … }` que rompe el campo nuevo)
- Modify: `docs/local-development.md:363` (la frase que describe `daemon.json`)

**Interfaces:**
- Consumes: nada nuevo.
- Produces:
  - `Config` gana `pub config_path: Option<PathBuf>` — la ruta con la que se cargó, o `None` si fueron los valores por defecto.
  - `discovery::render(addr, token, pid, config: Option<&Path>) -> Value` (cuatro argumentos)
  - `discovery::write(addr, token, config: Option<&Path>)`
  - `pub struct DaemonInfo { pub addr: String, pub token: Option<String>, pub pid: Option<u32>, pub config: Option<PathBuf> }`
  - `pub fn read_info() -> Option<DaemonInfo>` — lo que publica la TUI; `read()` se queda como está (addr y token) para los tres llamantes que ya existen.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-daemon/src/discovery.rs — dentro de `mod tests`
    #[test]
    fn render_publica_la_ruta_de_la_config() {
        let v = render("127.0.0.1:8080".parse().unwrap(), Some("t"), 7, Some(Path::new("config/lab/config.local.yaml")));
        assert_eq!(v["config"], json!("config/lab/config.local.yaml"));
        // Sin fichero, se publica `null`: la TUI ha de poder decir «valores por defecto».
        let sin = render("127.0.0.1:1".parse().unwrap(), None, 1, None);
        assert!(sin["config"].is_null());
    }

    #[test]
    fn read_info_devuelve_la_config_y_el_pid_cuando_estan() {
        let file = std::env::temp_dir().join(format!("jevalan-discovery-info-{}.json", std::process::id()));
        std::fs::write(
            &file,
            render("127.0.0.1:9000".parse().unwrap(), Some("s"), 42, Some(Path::new("c.yaml"))).to_string(),
        )
        .unwrap();
        let info = read_info_from(&file).unwrap();
        assert_eq!(info.addr, "127.0.0.1:9000");
        assert_eq!(info.pid, Some(42));
        assert_eq!(info.config.as_deref(), Some(Path::new("c.yaml")));
        // Un `daemon.json` viejo, sin los campos nuevos, sigue leyéndose: pid y config en `None`.
        std::fs::write(&file, json!({ "addr": "127.0.0.1:1", "token": null }).to_string()).unwrap();
        let viejo = read_info_from(&file).unwrap();
        assert_eq!(viejo.pid, None);
        assert_eq!(viejo.config, None);
        let _ = std::fs::remove_file(&file);
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jevalan-daemon discovery`
Expected: FAIL de compilación — `this function takes 3 arguments but 4 were supplied` y `cannot find function 'read_info_from'`.

- [ ] **Step 3: Implement `discovery.rs`**

```rust
// src/crates/jevalan-daemon/src/discovery.rs — sustituye a `render` y añade lo demás
/// Contenido del fichero: `{addr, token, pid, config}`. `config` es la ruta con la que se cargó la
/// configuración, o `null` si fueron los valores por defecto.
pub fn render(addr: SocketAddr, token: Option<&str>, pid: u32, config: Option<&Path>) -> Value {
    json!({ "addr": addr.to_string(), "token": token, "pid": pid, "config": config })
}

/// Lo que `daemon.json` publica, ya leído. `pid` y `config` son opcionales para que un fichero
/// escrito por una versión anterior siga sirviendo.
#[derive(Debug, Clone, PartialEq)]
pub struct DaemonInfo {
    pub addr: String,
    pub token: Option<String>,
    pub pid: Option<u32>,
    pub config: Option<PathBuf>,
}

/// Escribe el fichero con la ruta de su config, para que la TUI pueda contestar «¿con qué corre esto?».
pub fn write(addr: SocketAddr, token: Option<&str>, config: Option<&Path>) {
    let (Some(dir), Some(file)) = (data_dir(), path()) else { return };
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(file, render(addr, token, std::process::id(), config).to_string());
}

/// Dirección, token, pid y config de `daemon.json`; `None` si falta o no se entiende.
pub fn read_info() -> Option<DaemonInfo> {
    read_info_from(&path()?)
}

fn read_info_from(file: &Path) -> Option<DaemonInfo> {
    let texto = std::fs::read_to_string(file).ok()?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    Some(DaemonInfo {
        addr: v.get("addr")?.as_str()?.to_string(),
        token: v.get("token").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string),
        pid: v.get("pid").and_then(Value::as_u64).map(|p| p as u32),
        config: v.get("config").and_then(Value::as_str).map(PathBuf::from),
    })
}
```

- [ ] **Step 4: Add the field to `Config` and set it in `load`**

```rust
// src/crates/jevalan-daemon/src/config.rs — en `pub struct Config`
    /// La ruta con la que se cargó, o `None` si fueron los valores por defecto. Se publica en
    /// `daemon.json` para que la TUI pueda decir con qué config corre el daemon.
    pub config_path: Option<PathBuf>,
```

```rust
// src/crates/jevalan-daemon/src/config.rs — `build` recibe la ruta y la propaga
fn build(raw: RawConfig, env: &dyn Fn(&str) -> Option<String>, config_path: Option<PathBuf>) -> Result<Config, String> {
```

```rust
// src/crates/jevalan-daemon/src/config.rs — el final de `build`
    let hub = Hub { capabilities_dir, allow_exec, ..Hub::default() };
    Ok(Config { addr, token, backends, default_backend, flows_dir, hub, config_path })
```

```rust
// src/crates/jevalan-daemon/src/config.rs — en `load`, pasar la ruta
pub fn load(path: Option<&Path>, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String> {
    let path = path.map(Path::to_path_buf).or_else(|| env("JEVALAN_CONFIG").map(PathBuf::from));
    let raw = match &path {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("no se puede leer {}: {e}", p.display()))?;
            serde_yaml::from_str(&text).map_err(|e| format!("YAML inválido en {}: {e}", p.display()))?
        }
        None => RawConfig::default(),
    };
    build(raw, env, path)
}
```

Y los literales que rompe el campo nuevo, con `config_path: None` (son pruebas y mocks: no cargan de un fichero):

Run: `cargo build -p jevalan-daemon -p jevalan-lab` para que el compilador diga exactamente cuáles son. Están en `src/crates/jevalan-daemon/src/flows.rs:227`, `src/crates/jevalan-daemon/src/mock.rs:81` y `src/crates/jevalan-lab/src/lab.rs:42`, `:296`, `:664`.

- [ ] **Step 5: Pass the path where the daemon announces itself**

```rust
// src/crates/jevalan-daemon/src/lib.rs — en `run`, la línea 105
        discovery::write(addr, cfg.token.as_deref(), cfg.config_path.as_deref());
```

`serve_quiet` (el daemon embebido de `jevalan tui --demo`) **no** escribe `daemon.json` (sigue con `if !quiet`): es deliberado, para no pisar el del daemon de verdad.

- [ ] **Step 6: Update the doc line**

```markdown
<!-- docs/local-development.md:363 -->
1. Start the daemon (`jevalan serve`). Once listening it writes `daemon.json` (`addr`, `token`, `pid`
   and `config` — the config file it was loaded with, or `null` for the built-in defaults).
```

- [ ] **Step 7: Run tests to verify they pass**

Run: `cargo test -p jevalan-daemon discovery && cargo test -p jevalan-daemon -p jevalan-lab`
Expected: PASS. Si algún test de `jevalan-daemon` falla por el manifiesto v2 y no por esto, comprobar contra la base (`AGENTS.md` §8) antes de tocar nada.

- [ ] **Step 8: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan-daemon -p jevalan-lab --all-targets -- -D warnings
git add src/crates/jevalan-daemon src/crates/jevalan-lab docs/local-development.md
git commit -m "feat(daemon): daemon.json publica el fichero de config con el que corre"
```

---

### Task 7: La TUI dice la verdad, y la pantalla de configuración

**Files:**
- Modify: `src/crates/jevalan-tui/Cargo.toml` (dependencia de `jevalan-servers`)
- Modify: `src/crates/jevalan-tui/src/screen.rs` (`Ctx` gana el estado de los servidores)
- Create: `src/crates/jevalan-tui/src/screens/config.rs`
- Modify: `src/crates/jevalan-tui/src/screens/mod.rs` (declarar el módulo)
- Modify: `src/crates/jevalan/src/live.rs` (la cabecera: daemon, pid, config, y el aviso del `--config` ignorado)

**Interfaces:**
- Consumes: `jevalan_servers::{Registro, estado, arrancar, esperar, parar, validar, parchear, Cambio}`; `jevalan_daemon::discovery::{read_info, DaemonInfo}`.
- Produces:
  - `pub struct ConfigScreen { reg: Registro, ruta: PathBuf, cursor: usize, aviso: Option<String>, texto: String, cambios: Vec<Cambio>, lanzando: Option<String> }`
  - `ConfigScreen::nuevo(ruta: PathBuf) -> Result<Self, String>`
  - `impl Screen for ConfigScreen` con las teclas `s` (arrancar), `x` (parar), `e` (editar el valor), `w` (guardar), `r` (reiniciar el daemon), `Esc` (volver)
  - `Ctx` gana `pub daemon: Option<jevalan_daemon::discovery::DaemonInfo>` y `pub servidores: Vec<(String, jevalan_servers::Estado)>`

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-tui/src/screens/config.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_servers::Estado;

    /// Un registro de dos servidores, uno de ellos sin backend en la config.
    fn pantalla() -> ConfigScreen {
        let mut servers = std::collections::BTreeMap::new();
        for (n, p) in [("kev", 8009u16), ("laya", 8021)] {
            servers.insert(
                n.to_string(),
                jevalan_servers::Servidor {
                    nombre: n.into(),
                    port: p,
                    command: "cmd /c rem".into(),
                    cwd: std::path::PathBuf::from("."),
                    env: Default::default(),
                    ready_ms: 1_000,
                    log: std::path::PathBuf::from(format!("{n}.log")),
                },
            );
        }
        ConfigScreen {
            reg: jevalan_servers::Registro { config: None, servers },
            ruta: std::path::PathBuf::from("servers.yaml"),
            cursor: 0,
            aviso: None,
            texto: String::new(),
            cambios: Vec::new(),
            lanzando: None,
        }
    }

    #[test]
    fn el_cursor_recorre_los_servidores_sin_salirse() {
        let mut p = pantalla();
        assert_eq!(p.seleccionado().map(|(n, _)| n.as_str()), Some("kev"));
        p.bajar();
        assert_eq!(p.seleccionado().map(|(n, _)| n.as_str()), Some("laya"));
        p.bajar();
        assert_eq!(p.seleccionado().map(|(n, _)| n.as_str()), Some("laya"), "no se sale por abajo");
        p.subir();
        p.subir();
        assert_eq!(p.seleccionado().map(|(n, _)| n.as_str()), Some("kev"), "ni por arriba");
    }

    #[test]
    fn el_estado_se_pinta_con_el_motivo_cuando_lo_hay() {
        let p = pantalla();
        let dibujo = p.filas(&|_| Estado::SinArrancar);
        assert_eq!(dibujo.len(), 2);
        assert!(dibujo[0].contains("kev") && dibujo[0].contains(":8009"), "{:?}", dibujo[0]);
        // Y un puerto ajeno ha de decir de quién es.
        let ajeno = p.filas(&|_| Estado::PuertoAjeno { pid: 4321 });
        assert!(ajeno[0].contains("4321"), "{:?}", ajeno[0]);
    }

    #[test]
    fn guardar_valida_antes_y_no_escribe_si_el_daemon_lo_rechaza() {
        let mut p = pantalla();
        // Un cambio que rompe la config: la url deja de ser http.
        p.cambios.push(jevalan_servers::Cambio {
            backend: "kev".into(),
            clave: "url".into(),
            valor: "no-es-una-url".into(),
        });
        p.texto = "backends:\n  kev: { url: 'http://127.0.0.1:8009' }\ndefault_backend: kev\n".into();
        let r = p.guardar(&|_| None);
        assert!(r.is_err(), "ha de negarse: {r:?}");
        assert!(p.aviso.as_deref().is_some_and(|a| a.contains("url")), "y decir por qué: {:?}", p.aviso);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-tui config`
Expected: FAIL de compilación — `use of undeclared crate or module 'config'`.

- [ ] **Step 3: Write the screen**

```rust
// src/crates/jevalan-tui/src/screens/config.rs
//! La pantalla de configuración: los servidores locales, su estado y la config del daemon.

use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use jevalan_servers::{Cambio, Estado, Registro, Servidor};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};
use std::path::PathBuf;

/// Teclas de la pantalla; se anuncian en la banda inferior de la TUI.
const TECLAS: &[KeyHint] = &[
    KeyHint { key: "s", desc: "arrancar" },
    KeyHint { key: "x", desc: "parar" },
    KeyHint { key: "e", desc: "editar" },
    KeyHint { key: "w", desc: "guardar" },
    KeyHint { key: "r", desc: "reiniciar el daemon" },
    KeyHint { key: "esc", desc: "volver" },
];

/// El estado de la pantalla: el registro, el cursor, el aviso y los cambios sin guardar.
pub struct ConfigScreen {
    reg: Registro,
    ruta: PathBuf,
    cursor: usize,
    aviso: Option<String>,
    /// El texto de la config tal como se leyó: la fuente de verdad de la edición.
    texto: String,
    /// Los valores cambiados y aún sin guardar.
    cambios: Vec<Cambio>,
    /// El servidor que se está arrancando, si hay uno: el lanzamiento va en un hilo aparte.
    lanzando: Option<String>,
}

impl ConfigScreen {
    /// Abre la pantalla: lee el registro y, si declara una config, también su texto.
    pub fn nuevo(ruta: PathBuf) -> Result<Self, String> {
        let reg = jevalan_servers::leer(&ruta)?;
        let texto = match &reg.config {
            Some(p) => std::fs::read_to_string(p).unwrap_or_default(),
            None => String::new(),
        };
        Ok(Self { reg, ruta, cursor: 0, aviso: None, texto, cambios: Vec::new(), lanzando: None })
    }

    /// El servidor bajo el cursor, por nombre y con su definición.
    pub fn seleccionado(&self) -> Option<(&String, &Servidor)> {
        self.reg.servers.iter().nth(self.cursor)
    }

    pub fn bajar(&mut self) {
        if self.cursor + 1 < self.reg.servers.len() {
            self.cursor += 1;
        }
    }

    pub fn subir(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// Una línea por servidor. `sondear` se inyecta para poder probarlo sin procesos ni puertos.
    pub fn filas(&self, sondear: &dyn Fn(&Servidor) -> Estado) -> Vec<String> {
        self.reg
            .servers
            .values()
            .map(|s| {
                let estado = match sondear(s) {
                    Estado::Listo => "listo".to_string(),
                    Estado::Cargando => format!("cargando (hasta {} s)", s.ready_ms / 1000),
                    Estado::Caido => "caído".to_string(),
                    Estado::PuertoAjeno { pid } => format!("puerto ajeno (pid {pid})"),
                    Estado::SinArrancar => "sin arrancar".to_string(),
                };
                format!("{:<8} :{:<6} {estado}", s.nombre, s.port)
            })
            .collect()
    }

    /// Guarda la config: parchea el texto y lo valida **con las reglas del daemon** antes de escribir.
    pub fn guardar(&mut self, env: &dyn Fn(&str) -> Option<String>) -> Result<(), String> {
        let nuevo = jevalan_servers::parchear(&self.texto, &self.cambios)?;
        jevalan_servers::validar(&nuevo, env)?;
        let Some(p) = self.reg.config.clone() else {
            return Err("el registro no declara qué config editar".into());
        };
        std::fs::write(&p, &nuevo).map_err(|e| format!("no se puede escribir {}: {e}", p.display()))?;
        self.texto = nuevo;
        self.cambios.clear();
        self.aviso = Some(format!("guardado {}", p.display()));
        Ok(())
    }
}

impl Screen for ConfigScreen {
    fn update(&mut self, ctx: &mut Ctx, msg: &Msg) -> Option<Nav> {
        if let Msg::Key(k) = msg {
            use ratatui::crossterm::event::KeyCode;
            match k.code {
                KeyCode::Esc => return Some(Nav::Pop),
                KeyCode::Down | KeyCode::Char('j') => self.bajar(),
                KeyCode::Up | KeyCode::Char('k') => self.subir(),
                // El resto de las teclas necesitan el registro y el daemon: van en la tarea 8.
                _ => {}
            }
        }
        None
    }

    fn draw(&mut self, ctx: &Ctx, f: &mut Frame, area: Rect) {
        let filas = self.filas(&jevalan_servers::estado);
        let mut lineas: Vec<Line> = filas.iter().map(|t| Line::raw(t.clone())).collect();
        if let Some(a) = &self.aviso {
            lineas.push(Line::styled(a.clone(), Style::new().italic()));
        }
        let titulo = self
            .reg
            .config
            .as_ref()
            .map(|p| format!(" servidores · config: {} ", p.display()))
            .unwrap_or_else(|| " servidores ".to_string());
        f.render_widget(Paragraph::new(lineas).block(Block::bordered().title(titulo)), area);
        let _ = ctx;
    }

    fn keys(&self) -> &'static [KeyHint] {
        TECLAS
    }
}
```

- [ ] **Step 4: Wire it into `Ctx`, `screens/mod.rs` and the dashboard's `c` key**

```rust
// src/crates/jevalan-tui/src/screens/mod.rs
pub mod config;
```

```rust
// src/crates/jevalan-tui/src/screen.rs — en `Ctx`
    /// Lo que publica `daemon.json`: addr, token, pid y la config con la que corre. `None` con la
    /// fuente ficticia o si el daemon no se anunció.
    pub daemon: Option<jevalan_daemon::discovery::DaemonInfo>,
```

Y en `Ctx::new`, `daemon: None`. `jevalan-tui` gana la dependencia:

```toml
jevalan-daemon = { path = "../jevalan-daemon" }
jevalan-servers = { path = "../jevalan-servers" }
```

La tecla `c` del dashboard abre la pantalla:

```rust
// src/crates/jevalan-tui/src/screens/dashboard.rs — en el `update`, con las demás teclas
            KeyCode::Char('c') => {
                return match crate::screens::config::ConfigScreen::nuevo(jevalan_servers::ruta_por_defecto()) {
                    Ok(p) => Some(Nav::Push(Box::new(p))),
                    Err(e) => {
                        ctx.notice = Some((format!("sin pantalla de configuración: {e}"), ctx.now));
                        None
                    }
                };
            }
```

- [ ] **Step 5: Say the truth in the header (`src/crates/jevalan/src/live.rs`)**

```rust
// src/crates/jevalan/src/live.rs — al resolver el daemon
// Si hay daemon y se pasó `--config`, decirlo: hoy se ignora en silencio y eso costó una sesión.
if let Some(p) = &opts.config {
    if found_daemon {
        eprintln!(
            "aviso: hay un daemon en {base} y no se ha aplicado --config {}; \
             su config es {} (o los valores por defecto). Para usar la tuya, para el daemon y vuelve a lanzarlo.",
            p.display(),
            info.config.as_ref().map(|c| c.display().to_string()).unwrap_or_else(|| "desconocida".into())
        );
    }
}
```

Y la cabecera de la TUI (dashboard) muestra `daemon: <addr> (pid <pid>, config <ruta|valores por defecto>)`. La prueba:

```rust
// src/crates/jevalan-tui/src/screens/config.rs — dentro de `mod tests`
    #[test]
    fn la_cabecera_dice_con_que_config_corre_el_daemon() {
        let mut ctx = Ctx::new(crate::fx::FxMode::Off, std::time::Instant::now());
        ctx.daemon = Some(jevalan_daemon::discovery::DaemonInfo {
            addr: "127.0.0.1:8080".into(),
            token: None,
            pid: Some(4321),
            config: Some(std::path::PathBuf::from("config/lab/config.local.yaml")),
        });
        let texto = crate::screens::config::rotulo_daemon(&ctx);
        assert!(
            texto.contains("127.0.0.1:8080") && texto.contains("4321") && texto.contains("config.local.yaml"),
            "{texto}"
        );
        // Y sin config, ha de decir que son los valores por defecto, no callarse.
        ctx.daemon = Some(jevalan_daemon::discovery::DaemonInfo {
            addr: "127.0.0.1:8080".into(),
            token: None,
            pid: Some(4321),
            config: None,
        });
        assert!(crate::screens::config::rotulo_daemon(&ctx).contains("valores por defecto"));
    }
```

```rust
// src/crates/jevalan-tui/src/screens/config.rs — la función que pinta ese rótulo
/// El rótulo del daemon al que está conectada la TUI: a qué, con qué pid y con qué config.
pub fn rotulo_daemon(ctx: &Ctx) -> String {
    match &ctx.daemon {
        None => "sin daemon".to_string(),
        Some(d) => {
            let config = match &d.config {
                Some(p) => p.display().to_string(),
                None => "valores por defecto".to_string(),
            };
            let pid = d.pid.map(|p| format!(", pid {p}")).unwrap_or_default();
            format!("daemon: {}{pid}, config: {config}", d.addr)
        }
    }
}
```

Y donde el binario puebla el `Ctx` con lo que publica `daemon.json`:

```rust
// src/crates/jevalan/src/live.rs — al montar el contexto de la TUI
// `read_info` es el que trae pid y config; `read` sigue dando addr y token a quien solo necesita eso.
ctx.daemon = jevalan_daemon::discovery::read_info();
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test -p jevalan-tui && cargo test -p jevalan`
Expected: PASS — los cuatro de `config` y los cinco de la TUI, y `jevalan` entero. **Cuidado**: si la TUI tenía *snapshots* de `insta` del dashboard y la cabecera cambia, hay que revisarlos con `cargo insta review` y aceptar solo lo que diga la verdad nueva.

- [ ] **Step 7: Recordar el fichero de config elegido (spec §5.4)**

La spec exige que el fichero de config de la pantalla **se recuerde entre arranques, en el propio `servers.yaml` bajo `config:`**. Sin este paso, `Registro::escribir` no lo llama nadie y la elección se pierde al cerrar.

```rust
// src/crates/jevalan-tui/src/screens/config.rs — en `ConfigScreen`
    /// Fija el fichero de config que edita la pantalla y lo recuerda en el registro: la elección
    /// ha de sobrevivir al cierre (spec §5.4).
    pub fn elegir_config(&mut self, ruta: PathBuf) -> Result<(), String> {
        self.reg.config = Some(ruta);
        // Se relee el texto del fichero nuevo: el anterior ya no es la fuente de verdad.
        self.texto = std::fs::read_to_string(self.reg.config.as_ref().unwrap()).unwrap_or_default();
        self.cambios.clear();
        jevalan_servers::escribir(&self.ruta, &self.reg)
    }
```

```rust
// src/crates/jevalan-tui/src/screens/config.rs — dentro de `mod tests`
    #[test]
    fn la_config_elegida_se_recuerda_en_el_registro() {
        let dir = std::env::temp_dir().join(format!("jevalan-config-screen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let registro = dir.join("servers.yaml");
        let config = dir.join("local.yaml");
        let yaml = "server: { addr: '127.0.0.1:8080' }\n\
                    backends: { kev: { url: 'http://127.0.0.1:8009' } }\n\
                    default_backend: kev\n";
        std::fs::write(&config, yaml).unwrap();
        std::fs::write(&registro, "servers: {}\n").unwrap();

        let mut p = ConfigScreen::nuevo(registro.clone()).unwrap();
        p.elegir_config(config.clone()).unwrap();
        // Y lo que importa: sobrevive a volver a leer el registro, que es lo que pasa al reabrir.
        let releido = jevalan_servers::leer(&registro).unwrap();
        assert_eq!(releido.config.as_deref(), Some(config.as_path()));
        assert!(p.texto.contains("default_backend"), "y el texto es el del fichero nuevo");
        let _ = std::fs::remove_dir_all(&dir);
    }
```

Y la tecla que lo elige: `t` (de «toma este fichero») pide la ruta por la banda inferior, con el mismo patrón de edición que el inspector.

- [ ] **Step 8: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan-tui -p jevalan --all-targets -- -D warnings
git add src/crates/jevalan-tui src/crates/jevalan/src/live.rs src/crates/jevalan-tui/Cargo.toml Cargo.lock
git commit -m "feat(tui): la pantalla de servidores y un daemon que dice con que config corre"
```

---

### Task 8: Documentación y guion manual

**Files:**
- Modify: `docs/local-development.md` (sección nueva: los servidores locales y su pantalla)
- Modify: `README.md` (la fila del comando en «Command surface», y la lista del binario)
- Modify: `AGENTS.md` (una sección §10 con las cautelas del subcomando)

**Interfaces:**
- Consumes: todo lo anterior.
- Produces: la documentación que un humano y un agente siguen para arrancar Kev y Laya desde jevalan.

- [ ] **Step 1: Write the section**

```markdown
## Local model servers, and the config screen

Kev and Laya are the local decision models (`POST /v1/systemone`), and they are the backends
`config/lab/config.local.yaml` declares. jevalan does not guess how to start them: that lives in
`servers.yaml`, next to where you run it.

```yaml
config: 'config/lab/config.local.yaml'   # the file the screen edits; remembered between runs
servers:
  kev:
    port: 8009
    command: 'G:\dev\jev\kev\serve.bat 0.8b'   # run with `cmd /c`, so your serve.bat still works
    cwd: 'G:\dev\jev\kev'
    ready_ms: 180000                            # Kev takes one to two minutes to load weights
    log: 'kev-serve.log'                        # relative to `cwd`; appended, never truncated
```

```powershell
cargo run -p jevalan -- servers status     # what exists, what is alive, and how it crosses with the config
cargo run -p jevalan -- servers up kev     # detached: it survives jevalan; waits for the port
cargo run -p jevalan -- servers log kev    # the tail of its log — why it died, if it died
cargo run -p jevalan -- servers down kev   # only the pid jevalan wrote; never "whatever holds the port"
```

In the TUI, `c` opens the same thing as a screen: `s` starts, `x` stops, `e` edits a value, `w`
saves —validating the file with the daemon's own rules—, `r` restarts the daemon, `Esc` goes back.
Starting a server runs in its own thread: waiting two minutes for Kev does not freeze the screen.

Two honest limits: **`jevalan servers` never kills whatever holds a port it did not start**, and
**saving refuses** rather than rewrite a config it cannot patch without losing comments.
```

- [ ] **Step 2: Follow the script yourself, on the real machine**

Run, en este orden, y anotando lo que salga:

```powershell
cargo run -p jevalan -- servers status
cargo run -p jevalan -- servers up kev
cargo run -p jevalan -- servers status
cargo run -p jevalan -- servers down kev
```

Expected: `status` enseña Kev y Laya cruzados con la config; `up` espera y dice `listo`; `down` lo para. Y el caso que originó esto: con el venv movido, `up` ha de **enseñar la cola del log** con `No pyvenv.cfg file` en vez de morir en silencio.

- [ ] **Step 3: Add the row to `README.md` and the section to `AGENTS.md`**

```markdown
<!-- README.md — en la tabla de «Command surface» -->
| `jevalan servers {status,up,down,log,reiniciar}` | Local model servers: what exists, what is alive, and the daemon's config |
```

```markdown
<!-- README.md — en el bloque del layout, la línea del binario -->
  jevalan/          binary: tui, edit, serve, hook, lab, shadow, servers
```

```markdown
<!-- AGENTS.md — tras §9 -->
## 10. Local model servers: `jevalan servers`, and what it will not do

`servers.yaml` (next to where you run jevalan) says how the local models start: `port`, `command`
(a shell line, run with `cmd /c`), `cwd`, `env`, `ready_ms` and `log`. `jevalan servers status`
crosses it with the daemon's config and names the three reasons a backend can show up disconnected:
no server in the registry, a dead server, or a live server on a different port.

- `up` launches **detached**: the server outlives jevalan on purpose. Kev takes one to two minutes to
  load, so `up` waits up to `ready_ms` and reports `cargando` while it does.
- `down` kills **the pid jevalan wrote**, never "whatever holds the port". If the port is someone
  else's, it says so and leaves it alone.
- The config editor patches the text and validates with the daemon's own `config::load`, so it cannot
  write a file the daemon would refuse. It **refuses** rather than rewrite an entry it cannot patch
  without losing comments (block maps, anchors).
- `reiniciar` is the only destructive one: it kills the daemon and relaunches **the executable that
  was already running** (the installed one, usually) with the chosen config file. If a scheduled task
  had launched it, the relaunched daemon is no longer under that task, and it says so.
```

- [ ] **Step 4: Commit**

```bash
git add docs/local-development.md README.md AGENTS.md
git commit -m "docs: los servidores locales, el subcomando y su pantalla"
```

---

### Task 9: Reiniciar el daemon con la configuración elegida

**Files:**
- Modify: `src/crates/jevalan-servers/src/proceso.rs` (el relanzado por línea de órdenes)
- Modify: `src/crates/jevalan/src/servers.rs` (la función que orquesta)
- Modify: `src/crates/jevalan/src/main.rs` (la acción `reiniciar`)

**Interfaces:**
- Consumes: `jevalan_daemon::discovery::{read_info, DaemonInfo}`; `jevalan_servers::{Estado, arrancar, parar, esperar}`.
- Produces: `pub fn reiniciar_daemon(info: &DaemonInfo, config: &Path) -> Result<(), String>` y la acción `jevalan servers reiniciar [--config <ruta>]`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan/src/servers.rs — dentro de `mod tests`
    #[test]
    fn el_relanzado_usa_el_ejecutable_que_ya_corria_y_la_config_elegida() {
        let info = jevalan_daemon::discovery::DaemonInfo {
            addr: "127.0.0.1:8080".into(),
            token: None,
            pid: Some(4321),
            config: Some(std::path::PathBuf::from("config/lab/config.local.yaml")),
        };
        let orden = orden_de_relanzado(&info, std::path::Path::new("config/lab/otra.yaml"));
        assert!(orden.contains("serve"), "{orden}");
        assert!(orden.contains("--config"), "{orden}");
        assert!(orden.contains("config/lab/otra.yaml"), "ha de usar la config elegida, no la suya: {orden}");
        // Y el ejecutable: el del pid vivo si se puede leer su imagen; si no, el de este proceso.
        assert!(orden.contains("jevalan"), "ha de relanzar jevalan, no cualquier cosa: {orden}");
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan servers`
Expected: FAIL — `cannot find function 'orden_de_relanzado'`.

- [ ] **Step 3: Write the implementation**

```rust
// src/crates/jevalan/src/servers.rs — la orden de relanzado, separada para poder probarla
/// La línea de órdenes con la que relanzar el daemon: **el mismo ejecutable que ya corría** (la
/// imagen del pid vivo, que es lo honesto: el daemon suele ser el instalado, no el del repositorio)
/// y la config elegida.
pub fn orden_de_relanzado(info: &jevalan_daemon::discovery::DaemonInfo, config: &Path) -> String {
    let ejecutable = info
        .pid
        .and_then(imagen_de)
        .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string()))
        .unwrap_or_else(|| "jevalan".into());
    format!("{} serve --config {}", ejecutable, config.display())
}

/// La imagen del proceso `pid`, si el sistema la deja leer. Las pruebas del proceso no lo pueden
/// comprobar para un pid ajeno, así que un fallo devuelve `None` y se cae al ejecutable propio.
fn imagen_de(pid: u32) -> Option<String> {
    #[cfg(windows)]
    {
        // `wmic` está de salida en Windows 11; se usa la vía de PowerShell, que sigue estando.
        let salida = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("(Get-Process -Id {pid}).Path")])
            .output()
            .ok()?;
        let texto = String::from_utf8_lossy(&salida.stdout).trim().to_string();
        (!texto.is_empty()).then_some(texto)
    }
    #[cfg(not(windows))]
    {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok().map(|p| p.display().to_string())
    }
}

/// Para el daemon y lo relanza con `config`, desacoplado. Es lo único destructivo del diseño, así
/// que **pide confirmación explícita** en quien lo llama (`reiniciar` no la pide sola).
pub fn reiniciar_daemon(info: &jevalan_daemon::discovery::DaemonInfo, config: &Path) -> Result<(), String> {
    let pid = info.pid.ok_or("el daemon no publicó su pid: no se puede reiniciar a ciegas")?;
    let servidor = jevalan_servers::Servidor {
        nombre: "daemon".into(),
        port: puerto_de(&info.addr).unwrap_or(8080),
        command: orden_de_relanzado(info, config),
        cwd: std::env::current_dir().map_err(|e| format!("sin directorio de trabajo: {e}"))?,
        env: Default::default(),
        ready_ms: 20_000,
        log: std::env::temp_dir().join("jevalan-daemon.log"),
    };
    jevalan_servers::parar(&servidor)?;
    // `parar` usa el `.pid` del registro, y el daemon no está en él: se mata por su pid directamente.
    if jevalan_servers::pid_vivo(pid) {
        matar_pid(pid)?;
    }
    jevalan_servers::arrancar(&servidor)?;
    match jevalan_servers::esperar(&servidor) {
        Estado::Listo => Ok(()),
        otro => Err(format!("el daemon relanzado no contestó en {}: {otro:?}", info.addr)),
    }
}
```

`matar_pid` es el `matar` de `proceso.rs` hecho público: se añade `pub fn matar_pid(pid: u32) -> Result<(), String>` y `matar` pasa a llamarlo.

- [ ] **Step 4: Add the action**

```rust
// src/crates/jevalan/src/main.rs — en `ServersAccion`
    /// Reinicia el daemon con la config del registro (o la que se pase). Pide confirmación.
    Reiniciar {
        /// Fichero de config con el que relanzarlo; por defecto, el que declara el registro.
        #[arg(long)]
        config: Option<std::path::PathBuf>,
        /// No preguntar: para guiones.
        #[arg(long)]
        si: bool,
    },
```

```rust
// src/crates/jevalan/src/servers.rs — en `ejecutar`
        ServersAccion::Reiniciar { config, si } => {
            let reg = match leer_o_fallo(servers) {
                Ok(r) => r,
                Err(c) => return c,
            };
            let Some(cfg) = config.or(reg.config) else {
                return fallo("ni el registro ni --config dicen qué config usar");
            };
            let Some(info) = jevalan_daemon::discovery::read_info() else {
                return fallo("no hay daemon anunciado en daemon.json: no hay nada que reiniciar");
            };
            if !si && !confirmar(&format!("¿reiniciar el daemon con {}?", cfg.display())) {
                println!("cancelado");
                return std::process::ExitCode::SUCCESS;
            }
            match reiniciar_daemon(&info, &cfg) {
                Ok(()) => {
                    println!("daemon relanzado con {}", cfg.display());
                    // Si lo había lanzado la tarea programada, el relanzado queda fuera de ella: se dice.
                    println!("aviso: si lo lanzó la tarea «jevalan-daemon», ya no está bajo ella.");
                    std::process::ExitCode::SUCCESS
                }
                Err(e) => fallo(&e),
            }
        }
```

```rust
// src/crates/jevalan/src/servers.rs — la confirmación por consola
/// Pregunta por stdin; sin terminal (o sin respuesta) se entiende que no.
fn confirmar(pregunta: &str) -> bool {
    use std::io::Write;
    print!("{pregunta} [s/N] ");
    let _ = std::io::stdout().flush();
    let mut linea = String::new();
    match std::io::stdin().read_line(&mut linea) {
        Ok(0) | Err(_) => false,
        Ok(_) => matches!(linea.trim().to_ascii_lowercase().as_str(), "s" | "si" | "sí" | "y"),
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan servers && cargo test -p jevalan-servers`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
cargo fmt --all && cargo clippy -p jevalan -p jevalan-servers --all-targets -- -D warnings
git add src/crates/jevalan/src/servers.rs src/crates/jevalan/src/main.rs src/crates/jevalan-servers/src/proceso.rs
git commit -m "feat(servers): reiniciar el daemon con la config elegida"
```

---

## Notas de coordinación

- **El árbol está a medio migrar a manifest v2** (`AGENTS.md` §8) y **otra sesión tiene ficheros sin commitear** en `src/crates/jevalan/src/main.rs`, `src/crates/jevalan/tests/cli.rs` y los tests de `jevalan-daemon`. Antes de empezar la tarea 5 (que toca `main.rs`) y la 6 (que toca los tests del daemon), **comprobar que ese trabajo ha aterrizado o está quieto**; si no, empezar por las tareas 1 a 4, que estrenan un crate y no tocan nada suyo.
- **Orden por ficheros**: 1-4 (crate nuevo) → 5 (`main.rs`) → 6 (`daemon` y `lab`) → 7 (`tui` y `live.rs`) → 8 (docs). Cada tarea deja el árbol compilando.

