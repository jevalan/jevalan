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

/// Ruta del registro por defecto: `./servers.yaml`, junto a donde se ejecute jevalon.
pub fn ruta_por_defecto() -> PathBuf {
    PathBuf::from("./servers.yaml")
}

/// El directorio de datos donde viven los `.pid`: el mismo que ya usa `daemon.json`.
pub fn dir_pids() -> Option<PathBuf> {
    jevalon_daemon::discovery::data_dir().map(|d| d.join("servers"))
}

/// Lee el registro. Un fichero que no se entiende, o un servidor al que le falta lo indispensable,
/// se rechaza **con su motivo**: la pantalla ha de poder decirlo.
pub fn leer(ruta: &Path) -> Result<Registro, String> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| format!("no se puede leer {}: {e}", ruta.display()))?;
    let crudo: Crudo = serde_yaml::from_str(&texto).map_err(|e| format!("YAML inválido en {}: {e}", ruta.display()))?;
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

/// Escribe el registro. No conserva comentarios: el registro lo genera jevalon, no se edita a mano.
pub fn escribir(ruta: &Path, reg: &Registro) -> Result<(), String> {
    let texto = serde_yaml::to_string(reg).map_err(|e| format!("no se puede serializar: {e}"))?;
    if let Some(dir) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    }
    std::fs::write(ruta, texto).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EJEMPLO: &str = r#"# Cómo levantar los servidores de modelos locales en esta máquina.
# La clave de cada servidor es el nombre del backend en la config del daemon.
config: 'lab/config.local.yaml'   # el fichero que edita la pantalla; se recuerda aquí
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
            let dir = std::env::temp_dir().join(format!("jevalon-servers-{}-{n}", std::process::id()));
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

        assert_eq!(reg.config.as_deref(), Some(Path::new("lab/config.local.yaml")));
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
        let puerto_malo =
            tmp.put("b.yaml", "servers: { kev: { port: 0, command: x, cwd: 'C:\\', ready_ms: 1, log: l } }\n");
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
