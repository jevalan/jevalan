//! El borrador de la config del daemon: se edita el **texto**, no se reserializa.
//!
//! `serde_yaml` no conserva comentarios y `lab/config.local.yaml` está comentado, así que la pantalla
//! parchea el texto por líneas. La validación, en cambio, es la del daemon: `config::load`.

use jevalan_daemon::config::{Config, load};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Cuántos temporales ha pedido este proceso. Es lo que hace **único** el directorio de cada
/// validación, y no es un adorno: la pantalla valida mientras se teclea, y dos validaciones a la vez
/// —dos hilos de la TUI, o dos pruebas del propio crate, que corren en paralelo— compartirían
/// `config.yaml` y una borraría el directorio de la otra a mitad de lectura. Eso se manifiesta como
/// un «no se puede leer» sobre un texto que sí era bueno.
static TEMPORALES: AtomicU64 = AtomicU64::new(0);

// El temporal que acaba de usar **esta hebra**, para que una prueba pueda afirmar sobre el suyo y no
// sobre el de al lado. El contador de arriba es del proceso entero, así que con él solo no se puede
// distinguir «mi directorio» de «el de otra prueba que está corriendo a la vez»: esto sí.
//
// Va bajo `cfg(test)` porque en producción no hay nada que mirar aquí, y es una pila —y no un solo
// hueco— para que anidar validaciones no se pise a sí mismo.
#[cfg(test)]
thread_local! {
    static ULTIMO_TEMPORAL: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// El nombre del directorio temporal de la siguiente validación: el pid, para no pisar a otro
/// proceso, y un contador, para no pisarse a sí mismo.
fn nombre_temporal() -> String {
    format!("jevalan-borrador-{}-{}", std::process::id(), TEMPORALES.fetch_add(1, Ordering::Relaxed))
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
/// volver a la función para añadir el borrado en cada rama de salida es justo lo que se olvida. Que
/// el borrado sea «lo mejor que se pueda» —y no un error que propagar— es a propósito: no hay nada
/// que el llamante pueda hacer con un `%TEMP%` que no se deja limpiar, y fallar la validación por eso
/// sería convertir un problema de limpieza en uno de corrección.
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
/// El temporal es **uno por llamada** —el nombre lleva el pid y un contador— y se retira antes de
/// volver, con la guarda que también cubre la vuelta temprana del `?`, de modo que validar el borrador
/// mientras se teclea no deja rastro en disco ni estorba a la validación de al lado.
pub fn validar(texto: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String> {
    let dir = std::env::temp_dir().join(nombre_temporal());
    std::fs::create_dir_all(&dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    let guarda = Temporal(dir);
    #[cfg(test)]
    ULTIMO_TEMPORAL.with(|pila| pila.borrow_mut().push(guarda.0.clone()));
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
    let Some(cabeza) = lineas.iter().position(|l| l.trim_end() == "backends:" || l.starts_with("backends: {")) else {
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

    /// Una validación y **su** directorio, que se lee de [`ULTIMO_TEMPORAL`] —el de esta hebra— y no del
    /// contador del proceso. Ese contador no distingue «mi directorio» de «el de otra prueba que corre a
    /// la vez»: con él, una prueba lee restos que no son suyos y falla por una razón que no es la suya.
    fn validar_y_su_dir(texto: &str) -> (Result<Config, String>, PathBuf) {
        let resultado = validar(texto, &env_de);
        (resultado, ultimo_temporal())
    }

    /// El directorio que acaba de usar esta hebra.
    fn ultimo_temporal() -> PathBuf {
        ULTIMO_TEMPORAL.with(|pila| pila.borrow_mut().pop()).expect("validar ha de dejar su temporal anotado")
    }

    /// Que `ruta` ya no está en el disco.
    fn ha_desaparecido(ruta: &std::path::Path) {
        assert!(!ruta.exists(), "el temporal de la validación ha de desaparecer: {}", ruta.display());
    }

    /// `validar` escribe en su temporal y **lo retira**: el directorio de cada llamada desaparece antes
    /// de que la llamada vuelva —en el primer viaje, en el segundo, y también cuando la config es mala y
    /// se sale por el camino de error—. Un `?` que dejara el temporal atrás se vería aquí.
    #[test]
    fn validar_no_deja_restos_en_el_temporal() {
        let (resultado, dir) = validar_y_su_dir(CONFIG);
        assert!(resultado.is_ok(), "esta config es buena");
        ha_desaparecido(&dir);
        // Un segundo viaje, para que no sea la primera llamada la que limpia por casualidad.
        let (resultado, dir) = validar_y_su_dir(CONFIG);
        assert!(resultado.is_ok());
        ha_desaparecido(&dir);
        // Y una config que el daemon rechaza: el temporal se va igual.
        let (resultado, dir) = validar_y_su_dir("no es: [una config");
        assert!(resultado.is_err(), "este YAML no ha de validar");
        ha_desaparecido(&dir);
    }

    /// La guarda hace **las dos mitades de su contrato**, y se comprueban por separado a propósito:
    /// anotar el directorio —sin lo que las demás pruebas no podrían afirmar sobre «el suyo»— y
    /// retirarlo, que es lo que deja el `%TEMP%` limpio aunque la validación se salga por un `?`.
    ///
    /// El «mientras vive» se mira **desde dentro de la validación**: el `env` solo se llama en el
    /// `load`, cuando el directorio y su `config.yaml` ya están escritos y la guarda aún no ha caído.
    /// Retirar el directorio **al construirla** —el mutante que no guarda el suyo— hace que este
    /// «existe» falle, que es justo lo que hay que cazar: un `Drop` que no borra no se ve de otra forma,
    /// porque la validación siguiente reutiliza el nombre y limpia el rastro de la anterior.
    #[test]
    fn la_guarda_del_temporal_anota_el_suyo_y_lo_retira() {
        let existe_config = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let testigo = std::sync::Arc::clone(&existe_config);
        let mirando = move |_: &str| {
            // La pila se lee **ahora**, no al construir el cierre: entonces todavía no había nada.
            let vivo = ULTIMO_TEMPORAL.with(|pila| {
                pila.borrow().last().is_some_and(|ruta| ruta.exists() && ruta.join("config.yaml").exists())
            });
            testigo.store(vivo, Ordering::Relaxed);
            None
        };
        let resultado = validar(CONFIG, &mirando);
        assert!(resultado.is_ok(), "esta config es buena");
        assert!(
            existe_config.load(Ordering::Relaxed),
            "mientras la validación corre, su directorio y su config.yaml han de estar en el disco"
        );
        ha_desaparecido(&ultimo_temporal());
    }

    /// Dos validaciones **a la vez**, cada una con su directorio, y ninguna deja el suyo ni le estorba
    /// a la otra: las dos han de leer su config entera y decir que sí. Se comprueba con una config
    /// buena, que es la que obliga a leer el fichero de verdad.
    ///
    /// La barrera es lo que las hace coincidir —sin ella, una podría terminar antes de que la otra
    /// empezara y la prueba no mediría ninguna carrera—, y cada hilo devuelve **el suyo**, así que la
    /// afirmación no depende de lo que estén haciendo las demás pruebas del crate.
    #[test]
    fn validar_a_la_vez_no_se_pisan_ni_dejan_restos() {
        let barrera = std::sync::Arc::new(std::sync::Barrier::new(3));
        let correr = |barrera: std::sync::Arc<std::sync::Barrier>| {
            std::thread::spawn(move || {
                barrera.wait();
                let resultado = validar(CONFIG, &env_de);
                (resultado, ultimo_temporal())
            })
        };
        let una = correr(std::sync::Arc::clone(&barrera));
        let otra = correr(std::sync::Arc::clone(&barrera));
        barrera.wait();
        let (resultado_una, dir_una) = una.join().unwrap();
        let (resultado_otra, dir_otra) = otra.join().unwrap();
        assert!(resultado_una.is_ok() && resultado_otra.is_ok(), "las dos han de leer su config entera");
        assert_ne!(dir_una, dir_otra, "cada una ha de tener su propio directorio: {dir_una:?}");
        ha_desaparecido(&dir_una);
        ha_desaparecido(&dir_otra);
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
        // Y ha de ser **este** motivo, y no el genérico de «no se reconoce la entrada» de más abajo: el
        // plan admitía también «reconoce», pero esa palabra está en el otro mensaje, así que un
        // `parchear` que se saltara la entrada en bloque y siguiera buscaría pasaría por bueno.
        assert!(error.contains("bloque"), "ha de decir que está en bloque: {error}");
        assert!(!error.contains("no se reconoce la entrada"), "y no el mensaje de «no la encuentro»: {error}");
    }

    /// La url es un cambio más, y **el backend que se pide es el que se toca**: se prueba con los dos
    /// que hay en la config, porque el `backend` del `Cambio` es un parámetro y una sola llamada lo
    /// dejaría sin ejercitar. Con solo `laya`, un `parchear` que ignorase el nombre y escribiera
    /// siempre en la primera línea de `kev:` pasaría la prueba sin que nadie se enterara.
    #[test]
    fn parchear_la_url_es_un_cambio_mas() {
        for (backend, url_vieja, url_nueva) in [("laya", "8021", "9000"), ("kev", "8009", "9100")] {
            let cambios = [Cambio {
                backend: backend.into(),
                clave: "url".into(),
                valor: format!("http://127.0.0.1:{url_nueva}"),
            }];
            let nuevo = parchear(CONFIG, &cambios).unwrap();
            assert!(nuevo.contains(&format!("http://127.0.0.1:{url_nueva}")), "{nuevo}");
            assert_eq!(
                nuevo.matches(&format!("http://127.0.0.1:{url_vieja}")).count(),
                0,
                "la url vieja de «{backend}» ha de haber desaparecido: {nuevo}"
            );
        }
        // Y el espacio de más que separa `kev:` de su mapa sigue siendo suyo, porque `kev` no se tocó.
        let cambios = [Cambio { backend: "laya".into(), clave: "url".into(), valor: "http://127.0.0.1:9000".into() }];
        let nuevo = parchear(CONFIG, &cambios).unwrap();
        assert!(nuevo.contains("kev:  { url: 'http://127.0.0.1:8009'"), "kev sigue igual: {nuevo}");
        assert_eq!(nuevo.matches("8009").count(), 1, "la url de kev aparece una sola vez: {nuevo}");
    }

    // --- Pruebas añadidas: lo que el plan pide por escrito pero no afirma con un test. ---

    /// El `env` de la validación **llega al daemon**: una variable que el daemon mira ha de cambiar el
    /// veredicto. Sin esto, un `validar` que ignorara `env` pasaría los tres casos del plan, porque
    /// los tres se deciden sin entorno.
    #[test]
    fn validar_pasa_el_entorno_al_daemon() {
        let con_env = |clave: &str| (clave == "JEVALAN_ADDR").then(|| "no-es-una-dirección".to_string());
        let error = validar(CONFIG, &con_env).unwrap_err();
        assert!(error.contains("JEVALAN_ADDR") || error.contains("dirección inválida"), "{error}");
        // Y con el entorno de siempre, la misma config sí vale: el rechazo es del entorno, no del texto.
        assert!(validar_y_su_dir(CONFIG).0.is_ok());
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

    /// El borrador **no convierte** los finales de línea del fichero: un `config.yaml` en CRLF —que es
    /// lo que hay en Windows— ha de seguir en CRLF, o cada guardado dejaría el fichero entero como
    /// cambiado para el control de versiones.
    #[test]
    fn parchear_conserva_los_finales_de_linea_crlf() {
        let crlf = CONFIG.replace('\n', "\r\n");
        let cambios = [Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() }];
        let nuevo = parchear(&crlf, &cambios).unwrap();
        assert!(nuevo.contains("timeout_ms: 60000"), "{nuevo}");
        assert!(nuevo.contains("\r\n"), "ha de seguir en CRLF: {nuevo:?}");
        assert!(!nuevo.replace("\r\n", "").contains('\n'), "y no ha de mezclar los dos: {nuevo:?}");
        assert!(nuevo.ends_with("\r\n"), "y ha de acabar donde acababa: {nuevo:?}");
    }

    /// Y un fichero que **no** acaba en salto de línea no lo gana: el borrador no añade nada que el
    /// original no tuviera.
    #[test]
    fn parchear_no_anade_un_salto_de_linea_final_que_no_estaba() {
        let sin_final = CONFIG.trim_end_matches('\n');
        let cambios = [Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() }];
        let nuevo = parchear(sin_final, &cambios).unwrap();
        assert!(!nuevo.ends_with('\n'), "no ha de inventarse el final: {nuevo:?}");
        assert!(nuevo.contains("timeout_ms: 60000"), "{nuevo}");
    }

    /// El bloque `backends:` se reconoce por **su línea**, no por parecerse a ella: una línea que solo
    /// empiece por `backends` —aquí `backends_dir`, y bien podría ser un comentario— no puede tomarse
    /// por el bloque, o el rango quedaría vacío y el backend pedido se leería como si no existiera.
    ///
    /// El texto de esta prueba **no** lo valida el daemon (le sobra un campo): lo que se fija aquí es el
    /// parcheo del texto, que no ha de necesitar que la config sea válida para no tocar lo que no
    /// entiende.
    #[test]
    fn parchear_no_confunde_una_linea_que_empieza_por_backends_con_el_bloque() {
        let con_senuelo = CONFIG.replace("server:", "backends_dir: ./backends\nserver:");
        let cambios = [Cambio { backend: "kev".into(), clave: "timeout_ms".into(), valor: "60000".into() }];
        let nuevo = parchear(&con_senuelo, &cambios).unwrap();
        assert!(nuevo.contains("timeout_ms: 60000"), "el cambio ha de llegar a kev: {nuevo}");
        assert!(nuevo.contains("backends_dir: ./backends"), "y el señuelo ha de quedar intacto: {nuevo}");
    }
}
