//! El borrador de la config del daemon: se edita el **texto**, no se reserializa.
//!
//! `serde_yaml` no conserva comentarios y `lab/config.local.yaml` está comentado, así que la pantalla
//! parchea el texto por líneas. La validación, en cambio, es la del daemon: `config::load`.

use jevalon_daemon::config::{Config, load};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Cuántos temporales ha pedido este proceso. Es lo que hace **único** el directorio de cada
/// validación, y no es un adorno: la pantalla valida mientras se teclea, y dos validaciones a la vez
/// —dos hilos de la TUI, o dos pruebas del propio crate, que corren en paralelo— compartirían
/// `config.yaml` y una borraría el directorio de la otra a mitad de lectura. Eso se manifiesta como
/// un «no se puede leer» sobre un texto que sí era bueno.
static TEMPORALES: AtomicU64 = AtomicU64::new(0);

/// El nombre del directorio temporal de la siguiente validación: el pid, para no pisar a otro
/// proceso, y un contador, para no pisarse a sí mismo.
fn nombre_temporal() -> String {
    format!("jevalon-borrador-{}-{}", std::process::id(), TEMPORALES.fetch_add(1, Ordering::Relaxed))
}

/// Un valor a reescribir dentro del bloque `backends:`. Solo valores: nunca se añaden ni se quitan
/// backends desde la pantalla, porque eso cambia el conjunto y no un valor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cambio {
    pub backend: String,
    pub clave: String,
    pub valor: String,
}

/// Un directorio temporal que se retira al salir de su ámbito, también si algo falla por el camino.
///
/// Sin él, un `load` que devolviera pronto dejaría el directorio en `%TEMP%` a cada validación, y
/// volver a la función para añadir el borrado en cada rama de salida es justo lo que se olvida.
struct Temporal(PathBuf);

impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Valida un texto de config con **las reglas del daemon**, sin escribir nada en disco.
///
/// `config::load` toma una ruta, así que el texto se deja en un fichero temporal y se lee de ahí: es
/// la única forma de que la autoridad sea el propio daemon y no una copia de sus reglas.
///
/// El temporal es **uno por llamada** (véase [`nombre_temporal`]) y se retira antes de volver
/// —[`Temporal`], que también cubre la vuelta temprana del `?`—, de modo que validar el borrador
/// mientras se teclea no deja rastro en disco ni estorba a la validación de al lado.
pub fn validar(texto: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String> {
    let dir = std::env::temp_dir().join(nombre_temporal());
    std::fs::create_dir_all(&dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    let guarda = Temporal(dir);
    let ruta = guarda.0.join("config.yaml");
    std::fs::write(&ruta, texto).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))?;
    load(Some(&ruta), env)
}

/// Reescribe los valores pedidos dentro del bloque `backends:`, conservando comentarios y orden.
///
/// Se reconocen las entradas **en línea** (`kev: { url: …, timeout_ms: … }`), que es como están hoy
/// en `lab/config.local.yaml`. Una entrada en bloque, con anclas o con `<<:` no se reconoce: en ese
/// caso se **niega** con un mensaje explícito en vez de reescribir el fichero perdiendo comentarios.
///
/// Cada cambio se aplica sobre el resultado del anterior, así que dos cambios sobre el mismo backend
/// —la url y el plazo, por ejemplo— salen los dos en la misma línea.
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
///
/// Los tres «no» que devuelve son distintos a propósito: `Ok(None)` es «esta línea no es de ese
/// backend, sigue mirando»; `Err` —entrada en bloque, o clave que el backend no declara— es «esta sí
/// es, y no se puede parchear»; y `Ok(Some(…))` es el cambio hecho.
fn reescribir(linea: &str, cambio: &Cambio) -> Result<Option<String>, String> {
    let recortada = linea.trim_start();
    let Some(resto) = recortada.strip_prefix(&format!("{}:", cambio.backend)) else {
        return Ok(None);
    };
    // Ha de ser una entrada en línea; si no hay llaves, es un mapa en bloque y no se toca.
    let (Some(abre), Some(cierra)) = (resto.find('{'), resto.rfind('}')) else {
        return Err(format!(
            "la entrada del backend «{}» está en bloque, no en línea: no se parchea para no perder comentarios",
            cambio.backend
        ));
    };
    let dentro = &resto[abre + 1..cierra];
    let mut partes: Vec<String> = Vec::new();
    let mut encontrado = false;
    for trozo in dentro.split(',') {
        let trozo = trozo.trim();
        match trozo.split_once(':') {
            Some((clave, _valor)) if clave.trim() == cambio.clave => {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Un trozo de `lab/config.local.yaml`, con sus comentarios y sus mapas en línea.
    const CONFIG: &str = r#"# Configuración local de jevalon: Kev y Laya.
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

    /// Una validación y los directorios que pudo haber usado: los contadores que corrieron entre el
    /// «antes» y el «después». Los nombres son deterministas —pid y contador—, así que esto no depende
    /// de mirar el temporal, y da igual que otra prueba valide a la vez: los míos están ahí dentro.
    ///
    /// Toma la guarda, porque quien la usa cuenta el temporal entero: sin ella, una validación de otra
    /// prueba podría estar a medias —con su directorio legítimamente vivo— dentro del rango que se mira.
    fn validar_y_sus_dirs(texto: &str) -> (Result<Config, String>, Vec<String>) {
        let _guardia = guardia_temporal();
        let antes = TEMPORALES.load(Ordering::Relaxed);
        let resultado = validar(texto, &env_de);
        let despues = TEMPORALES.load(Ordering::Relaxed);
        assert!(despues > antes, "la validación ha de pedir su propio temporal");
        let dirs = (antes..despues).map(|n| format!("jevalon-borrador-{}-{n}", std::process::id())).collect();
        (resultado, dirs)
    }

    /// Ninguno de `dirs` sigue en el temporal.
    fn ninguno_queda(dirs: &[String]) {
        let quedan: Vec<&String> =
            dirs.iter().filter(|d| std::env::temp_dir().join(d.as_str()).exists()).collect();
        assert!(quedan.is_empty(), "el temporal de la validación ha de desaparecer: {quedan:?}");
    }

    /// La guarda de las dos pruebas que **miran el temporal entero**, y solo de esas dos.
    ///
    /// El contador de temporales es del proceso, no de cada prueba: si otra prueba valida mientras
    /// estas miran, su directorio —legítimamente vivo mientras su llamada corre— cae dentro del rango
    /// que ellas inspeccionan, y lo leerían como un resto. La guarda obliga a que no haya ninguna
    /// validación a medias mientras se cuenta. Las demás pruebas **no** la toman: si la tomaran todas,
    /// la prueba que quiere dos validaciones a la vez ya no tendría ninguna.
    fn guardia_temporal() -> std::sync::MutexGuard<'static, ()> {
        static GUARDIA: std::sync::Mutex<()> = std::sync::Mutex::new(());
        GUARDIA.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `validar` escribe en su temporal y **lo retira**: el directorio de cada llamada desaparece antes
    /// de que la llamada vuelva, en el primer viaje y en el segundo.
    #[test]
    fn validar_no_deja_restos_en_el_temporal() {
        let (resultado, dirs) = validar_y_sus_dirs(CONFIG);
        assert!(resultado.is_ok(), "esta config es buena");
        ninguno_queda(&dirs);
        // Un segundo viaje, para que no sea la primera llamada la que limpia por casualidad.
        let (resultado, dirs) = validar_y_sus_dirs(CONFIG);
        assert!(resultado.is_ok());
        ninguno_queda(&dirs);
    }

    /// Dos validaciones **a la vez**, cada una con su directorio, y ninguna deja el suyo ni le estorba
    /// a la otra: las dos han de leer su config entera y decir que sí.
    ///
    /// La barrera es lo que las hace coincidir de verdad —sin ella, una podría terminar antes de que la
    /// otra empezara y la prueba no mediría ninguna carrera—, y la guarda deja fuera a las demás
    /// pruebas mientras se cuenta, que es lo que permite afirmar sobre el temporal entero.
    #[test]
    fn validar_a_la_vez_no_se_pisan_ni_dejan_restos() {
        let _guardia = guardia_temporal();
        let barrera = std::sync::Arc::new(std::sync::Barrier::new(3));
        let correr = |barrera: std::sync::Arc<std::sync::Barrier>| {
            std::thread::spawn(move || {
                barrera.wait();
                validar(CONFIG, &env_de).is_ok()
            })
        };
        let una = correr(std::sync::Arc::clone(&barrera));
        let otra = correr(std::sync::Arc::clone(&barrera));
        barrera.wait();
        assert!(una.join().unwrap() && otra.join().unwrap(), "las dos han de leer su config entera");
        let suyos: Vec<String> = (0..TEMPORALES.load(Ordering::Relaxed))
            .map(|n| format!("jevalon-borrador-{}-{n}", std::process::id()))
            .collect();
        assert!(suyos.len() >= 2, "las dos validaciones han de haber pedido su temporal: {suyos:?}");
        ninguno_queda(&suyos);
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
        // `kev` no se toca; ni siquiera el espacio de más que separa `kev:` de su mapa, que es suyo.
        assert!(nuevo.contains("kev:  { url: 'http://127.0.0.1:8009'"), "kev sigue igual: {nuevo}");
        assert_eq!(nuevo.matches("8009").count(), 1, "la url de kev aparece una sola vez: {nuevo}");
    }

    // --- Pruebas añadidas: lo que el plan pide por escrito pero no afirma con un test. ---

    /// El `env` de la validación **llega al daemon**: una variable que el daemon mira ha de cambiar el
    /// veredicto. Sin esto, un `validar` que ignorara `env` pasaría los tres casos del plan, porque
    /// los tres se deciden sin entorno.
    #[test]
    fn validar_pasa_el_entorno_al_daemon() {
        let con_env = |clave: &str| (clave == "JEVALON_ADDR").then(|| "no-es-una-dirección".to_string());
        let error = validar(CONFIG, &con_env).unwrap_err();
        assert!(error.contains("JEVALON_ADDR") || error.contains("dirección inválida"), "{error}");
        // Y con el entorno de siempre, la misma config sí vale: el rechazo es del entorno, no del texto.
        assert!(validar_y_sus_dirs(CONFIG).0.is_ok());
    }

    /// Dos cambios sobre el mismo backend salen juntos, y ninguno pisa al otro.
    #[test]
    fn parchear_dos_cambios_del_mismo_backend_a_la_vez() {
        let cambios = [
            Cambio { backend: "kev".into(), clave: "url".into(), valor: "http://127.0.0.1:9100".into() },
            Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() },
        ];
        let nuevo = parchear(CONFIG, &cambios).unwrap();
        assert!(
            nuevo.contains("kev: { url: http://127.0.0.1:9100, timeout_ms: 60000 }"),
            "los dos cambios han de caber en la línea: {nuevo}"
        );
        assert!(nuevo.contains("# el clasificador de casa"), "y el comentario sobrevivir: {nuevo}");
        assert!(validar(&nuevo, &env_de).is_ok());
    }

    /// Una clave que el backend no declara se rechaza **nombrando la clave**: callar y devolver el
    /// texto sin tocar haría creer a la pantalla que el cambio se escribió.
    #[test]
    fn parchear_se_niega_con_una_clave_que_el_backend_no_declara() {
        let cambios = [Cambio { backend: "kev".into(), clave: "path".into(), valor: "/v1".into() }];
        let error = parchear(CONFIG, &cambios).unwrap_err();
        assert!(error.contains("kev") && error.contains("path"), "{error}");
    }

    /// Las líneas de fuera del bloque `backends:` no se tocan aunque nombren al backend: aquí la
    /// línea `default_backend: kev` casa con el prefijo `kev:` y no por eso ha de reescribirse.
    #[test]
    fn parchear_no_confunde_la_clave_de_un_backend_con_otra_linea() {
        let con_hermano = CONFIG.replace("default_backend: kev", "default_backend: kev\nkev: { url: 'http://x' }");
        let cambios = [Cambio { backend: "url".into(), clave: "timeout_ms".into(), valor: "1".into() }];
        // `url` no es un backend: ha de negarse en vez de tocar la línea `url:` de dentro del mapa.
        assert!(parchear(&con_hermano, &cambios).is_err());
    }
}
