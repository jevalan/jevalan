//! Arrancar, sondear y parar servidores locales. Sin UI: la pantalla solo pinta lo que sale de aquí.

use crate::registro::{Servidor, dir_pids};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// Lo que se puede decir de un servidor mirando su `.pid` y su puerto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Estado {
    /// El puerto contesta **y** el proceso es nuestro.
    Listo,
    /// Hay un proceso nuestro vivo, pero el puerto aún no contesta: está cargando.
    Cargando,
    /// Ni puerto ni proceso: se cayó, o nunca llegó a arrancar.
    Caido,
    /// El puerto lo ocupa otro: se dice **con su pid**, que es lo que pide la spec (§7).
    ///
    /// El `pid` viaja en 0 cuando el sistema no lo quiere decir —`netstat` ausente, o su salida en
    /// un idioma que no se entiende—: no se finge un pid.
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
///
/// Un fichero que diga `0` se lee como si no hubiera pid: el 0 no es un pid utilizable —[`pid_vivo`]
/// lo rechaza de entrada, y [`escribir_pid`] nunca lo escribe—, y distinguir «cero» de «ilegible»
/// obligaría a cada llamante a filtrarlo otra vez. La consecuencia, dicha: un `.pid` con 0 se
/// comporta como un `.pid` que no está.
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
///
/// **No lo llama [`estado`]**, que no escribe: un `.pid` caduco se limpia cuando alguien decide
/// —arrancar de nuevo, parar (tarea 3)—, no como efecto colateral de mirar. Si [`estado`] lo borrara,
/// dos llamadas seguidas dirían cosas distintas, y quien tenga que decidir no podría fiarse de la
/// segunda.
pub fn borrar_pid(nombre: &str) {
    if let Some(ruta) = ruta_pid(nombre) {
        let _ = std::fs::remove_file(ruta);
    }
}

/// El pid que `netstat` atribuye a quien escucha en `port`, leído de su salida.
///
/// Una línea de escucha es `  TCP    127.0.0.1:8009    0.0.0.0:0    LISTENING    1234`: cinco campos,
/// el cuarto `LISTENING` y el quinto el pid. Se separa de [`proceso_de_puerto`] para poder probar el
/// parseo sin depender de que `netstat` exista o conteste: lo que puede faltar es el programa, no el
/// formato. El cotejo del puerto es por el número entero —`ends_with(":8009")`— para que `:8021` no
/// valga por `:21`, y vale igual para una dirección entre corchetes (`[::]:8009`).
///
/// Solo lo llama la rama de Windows de [`proceso_de_puerto`], así que en Linux y macOS quedaría sin
/// usar y `clippy --all-targets -- -D warnings` se caería por código muerto: de ahí el `allow`, que
/// no tapa un descuido sino una consecuencia del `cfg`. El día que la otra rama aprenda `ss`/`lsof`,
/// lo alimentará esta misma función, sin tocar el `allow`.
#[allow(dead_code)]
fn pid_en_netstat(texto: &str, port: u16) -> Option<u32> {
    let sufijo = format!(":{port}");
    for linea in texto.lines() {
        let campos: Vec<&str> = linea.split_whitespace().collect();
        if campos.len() >= 5
            && campos[3] == "LISTENING"
            && campos[1].ends_with(&sufijo)
            && let Ok(pid) = campos[4].parse()
        {
            return Some(pid);
        }
    }
    None
}

/// El pid de quien escucha en `port`, si el sistema lo dice. Se pregunta solo cuando hace falta —un
/// puerto ocupado que no es nuestro—, porque `netstat` tarda cientos de milisegundos.
///
/// Cuando no se puede saber —sin `netstat`, o con una salida que no se entiende— devuelve `None`, y
/// quien llame decidirá si eso es un 0 o un silencio. No se adivina un pid.
pub fn proceso_de_puerto(port: u16) -> Option<u32> {
    #[cfg(windows)]
    {
        let salida = std::process::Command::new("netstat").args(["-ano", "-p", "TCP"]).output().ok()?;
        pid_en_netstat(&String::from_utf8_lossy(&salida.stdout), port)
    }
    #[cfg(not(windows))]
    {
        let _ = port;
        None // `ss`/`lsof` cuando haga falta: hoy solo se soporta Windows para los servidores locales.
    }
}

/// El estado de un servidor. **No escribe nada**: dos llamadas seguidas dan lo mismo, que es lo que
/// permite a quien lo consume (arrancar, la pantalla) decidir con un solo resultado.
///
/// El puerto es la señal que no engaña; el `.pid` dice si el proceso es nuestro. Sin `.pid` propio,
/// un puerto que contesta es de otro —el `ollama` de turno, un vecino, un `serve.bat` lanzado a mano
/// del que nadie anotó el pid— y se dice con su pid: darlo por `Listo` sería atribuirnos un proceso
/// que no arrancamos, que es justo lo que la spec §7 prohíbe.
pub fn estado(s: &Servidor) -> Estado {
    let nuestro = pid_de(&s.nombre);
    let vivo = nuestro.is_some_and(pid_vivo);
    if puerto_contesta(s.port) {
        if vivo {
            return Estado::Listo;
        }
        // Contesta y no es nuestro: se dice **con el pid de quien lo ocupa**, que es lo que pide la
        // spec (§7). `0` cuando el sistema no lo quiere decir: no se finge un pid.
        return Estado::PuertoAjeno { pid: proceso_de_puerto(s.port).unwrap_or(0) };
    }
    match nuestro {
        // `vivo` ya está medido arriba: volver a preguntar por el mismo proceso costaría otro
        // `tasklist` —cientos de milisegundos— y podría contestar otra cosa a mitad de la misma
        // llamada, que es exactamente lo que este rediseño quita de en medio.
        Some(_) if vivo => Estado::Cargando,
        Some(_) => Estado::Caido,
        None => Estado::SinArrancar,
    }
}

#[cfg(test)]
mod tests {
    //! Estas pruebas **no son herméticas**, y conviene saberlo: escriben `.pid` de verdad en el
    //! directorio de datos de jevalon (`%LOCALAPPDATA%\jevalon\servers`, véase `registro::dir_pids`),
    //! lanzan procesos hijos y abren puertos de verdad. Por eso cada prueba usa su propio nombre de
    //! servidor —corren en paralelo y comparten el directorio—, y por eso un pánico a mitad puede
    //! dejar un `.pid` huérfano y un hijo vivo: es el precio de probar lo que se toca.

    use super::*;
    use std::net::TcpListener;
    use std::path::PathBuf;

    /// Un puerto en el que nadie escucha y que **nadie nos puede quitar**: uno por debajo del rango
    /// dinámico de TCP, que aquí empieza en 1024 (`netsh int ipv4 show dynamicport tcp`: inicio 1024,
    /// 64511 puertos) y llega hasta el 65535. El sistema reparte los efímeros de ahí, en orden, así
    /// que un puerto alto —el `47_313` que hubo aquí— puede serle asignado a otra prueba a mitad de
    /// la corrida; uno por debajo de 1024, nunca. En Unix hay un motivo de más: sin privilegios no
    /// se puede ocupar.
    ///
    /// No se usa un `TcpListener` propio «vinculado pero sin escuchar», que sería lo ideal, porque en
    /// Rust **no existe**: `TcpListener::bind` llama a `listen` por dentro y contesta —medido; ver el
    /// informe—. Un puerto sordo ha de ser, por fuerza, un número que nadie ocupe.
    ///
    /// Lo que este número sí puede encontrarse: un servicio que ya estuviera escuchando aquí. Si eso
    /// pasa, la prueba cae **siempre y en el mismo sitio**, no a veces; entonces se elige otro puerto
    /// por debajo de 1024 y se deja dicho por qué.
    const PUERTO_SORDO: u16 = 471;

    /// Un servidor verosímil y completo, con el nombre que le dé la prueba que lo usa.
    fn servidor(nombre: &str, port: u16) -> Servidor {
        Servidor {
            nombre: nombre.to_string(),
            port,
            command: "cmd /c rem nada".into(),
            cwd: PathBuf::from("."),
            env: Default::default(),
            ready_ms: 1_000,
            log: PathBuf::from("prueba.log"),
        }
    }

    /// Un nombre que solo usa esta prueba, para no pisar el `.pid` de otra que corra a la vez.
    fn nombre(etiqueta: &str) -> String {
        format!("prueba-{etiqueta}-{}", std::process::id())
    }

    /// Un hijo de verdad, que vive unos segundos y muere al soltarse.
    ///
    /// Existe porque usar `std::process::id()` para probar los `.pid` no distingue nada: el pid
    /// propio está vivo por definición, así que una implementación que se saltara el fichero y
    /// asumiera el pid del test pasaría igual. Un hijo ajeno, al que además se puede matar, sí
    /// distingue. Y muere en `Drop` para que un pánico no deje un `ping` huérfano.
    struct Hijo(std::process::Child);

    impl Hijo {
        fn new() -> Self {
            #[cfg(windows)]
            let hijo = std::process::Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            #[cfg(not(windows))]
            let hijo = std::process::Command::new("sleep").arg("30").spawn().unwrap();
            Self(hijo)
        }

        fn pid(&self) -> u32 {
            self.0.id()
        }

        fn matar(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Drop for Hijo {
        fn drop(&mut self) {
            self.matar();
        }
    }

    #[test]
    fn la_sonda_distingue_un_puerto_escuchando_de_uno_cerrado() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let vivo = l.local_addr().unwrap().port();
        assert!(puerto_contesta(vivo), "un listener ha de contestar");
        assert!(
            !puerto_contesta(PUERTO_SORDO),
            "algo escucha en el {PUERTO_SORDO} en esta máquina: pon otro puerto por debajo de 1024 en \
             `PUERTO_SORDO` y dilo, porque no es la sonda quien falla"
        );
    }

    #[test]
    fn un_proceso_vivo_se_reconoce_y_uno_muerto_no() {
        let mut hijo = Hijo::new();
        let pid = hijo.pid();
        assert!(pid_vivo(pid), "el hijo está vivo");
        hijo.matar();
        assert!(!pid_vivo(pid), "y una vez muerto, ya no");
        assert!(pid_vivo(std::process::id()), "este mismo proceso está vivo");
        // Un pid que no puede existir en Windows: se rechaza el 0 y los enormes.
        assert!(!pid_vivo(0));
        assert!(!pid_vivo(u32::MAX));
    }

    #[test]
    fn el_estado_cuenta_las_cuatro_situaciones() {
        let nombre = nombre("cuatro");

        // Sin `.pid` y sin nadie en el puerto: no se ha arrancado.
        assert_eq!(estado(&servidor(&nombre, PUERTO_SORDO)), Estado::SinArrancar);

        // Con un hijo de verdad vivo y el puerto callado: está cargando. El pid no es el nuestro, así
        // que la prueba no puede pasar por «asumir el pid propio».
        let mut hijo = Hijo::new();
        let pid = hijo.pid();
        escribir_pid(&nombre, pid).unwrap();
        assert_eq!(estado(&servidor(&nombre, PUERTO_SORDO)), Estado::Cargando);

        // Con el puerto contestando **y** el proceso vivo: listo.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(estado(&servidor(&nombre, l.local_addr().unwrap().port())), Estado::Listo);
        drop(l);

        // Y una vez muerto el hijo: caído, con el `.pid` todavía en su sitio —`estado` no lo borra—.
        hijo.matar();
        assert_eq!(estado(&servidor(&nombre, PUERTO_SORDO)), Estado::Caido);
        assert_eq!(pid_de(&nombre), Some(pid), "`estado` lee y no borra el `.pid` caduco");
        borrar_pid(&nombre);
    }

    #[test]
    fn un_puerto_ocupado_por_un_ajeno_se_senala_con_su_pid() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = l.local_addr().unwrap().port();
        let nombre = nombre("ajeno");
        let s = servidor(&nombre, puerto);

        // Sin `.pid` nuestro —el caso corriente: `ollama`, un vecino— el puerto no es nuestro, y no se
        // disfraza de `Listo`. El pid ha de ser el que da `netstat`; si `netstat` no contesta, 0,
        // porque no se finge un pid.
        match (estado(&s), proceso_de_puerto(puerto)) {
            (Estado::PuertoAjeno { pid }, Some(esperado)) => {
                assert_eq!(pid, esperado, "el estado ha de llevar el pid que da netstat");
                // Y el listener es de este mismo proceso, así que ese pid ha de ser el nuestro.
                assert_eq!(esperado, std::process::id(), "el listener es de este mismo proceso");
            }
            (Estado::PuertoAjeno { pid }, None) => {
                assert_eq!(pid, 0, "sin netstat no se finge un pid");
                // En voz alta, para que `--nocapture` deje constancia de por qué no se afirmó más.
                eprintln!("netstat no contestó por {puerto}: no se pudo afirmar el pid ajeno");
            }
            (otro, _) => panic!("un puerto ajeno ha de señalarse como tal, y salió {otro:?}"),
        }

        // Un `.pid` caduco no lo cambia: el puerto sigue siendo de otro, y el fichero se queda donde
        // está —limpiarlo es de quien arranque o pare, no de quien mira—.
        escribir_pid(&nombre, u32::MAX).unwrap();
        let primero = estado(&s);
        assert!(matches!(primero, Estado::PuertoAjeno { .. }), "{primero:?}");
        assert_eq!(estado(&s), primero, "`estado` ha de ser idempotente");
        assert_eq!(pid_de(&nombre), Some(u32::MAX), "`estado` no ha de borrar el `.pid`");

        // Y con un `.pid` de un proceso vivo y el puerto contestando, el puerto sí es nuestro.
        let mut hijo = Hijo::new();
        escribir_pid(&nombre, hijo.pid()).unwrap();
        assert_eq!(estado(&s), Estado::Listo);
        hijo.matar();
        borrar_pid(&nombre);
        let _ = l;
    }

    /// El invariante que trae el rediseño: `estado` lee y no escribe, así que dos llamadas seguidas
    /// dan lo mismo en los dos casos que antes cambiaban de tick a tick.
    #[test]
    fn el_estado_dos_veces_seguidas_da_lo_mismo() {
        // Puerto sordo con `.pid` caduco: antes decía `Caido` y a la segunda `SinArrancar`, porque
        // borraba el fichero al detectarlo.
        let caido = nombre("idempotente-caido");
        escribir_pid(&caido, u32::MAX).unwrap();
        let sordo = servidor(&caido, PUERTO_SORDO);
        assert_eq!(estado(&sordo), Estado::Caido);
        assert_eq!(estado(&sordo), Estado::Caido, "la segunda llamada ha de decir lo mismo");
        assert_eq!(pid_de(&caido), Some(u32::MAX), "y el `.pid` caduco sigue donde estaba");
        borrar_pid(&caido);

        // Puerto ocupado con `.pid` caduco: antes decía `PuertoAjeno` y a la segunda `Listo`.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ajeno_nombre = nombre("idempotente-ajeno");
        escribir_pid(&ajeno_nombre, u32::MAX).unwrap();
        let ajeno = servidor(&ajeno_nombre, l.local_addr().unwrap().port());
        let primero = estado(&ajeno);
        assert!(matches!(primero, Estado::PuertoAjeno { .. }), "{primero:?}");
        assert_eq!(estado(&ajeno), primero, "la segunda llamada ha de decir lo mismo");
        assert_eq!(pid_de(&ajeno_nombre), Some(u32::MAX), "y el `.pid` caduco sigue donde estaba");
        borrar_pid(&ajeno_nombre);
    }

    /// El 0 no es un pid: un fichero que lo diga se lee como si no hubiera pid. Se decide así —y no
    /// distinguiendo «cero» de «ilegible»— porque `pid_vivo(0)` es falso por definición y
    /// `escribir_pid` nunca lo escribe: distinguirlo obligaría a cada llamante a filtrarlo otra vez.
    #[test]
    fn un_pid_cero_en_el_fichero_no_cuenta_como_pid() {
        let nombre = nombre("cero");
        escribir_pid(&nombre, 0).unwrap();
        assert_eq!(pid_de(&nombre), None, "el 0 no es un pid utilizable");
        assert_eq!(estado(&servidor(&nombre, PUERTO_SORDO)), Estado::SinArrancar);

        // Y con el puerto contestando, un `.pid` que dice 0 tampoco nos hace dueños del puerto.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let ocupado = servidor(&nombre, l.local_addr().unwrap().port());
        let visto = estado(&ocupado);
        assert!(matches!(visto, Estado::PuertoAjeno { .. }), "{visto:?}");
        borrar_pid(&nombre);
    }

    /// La salida de `netstat -ano -p TCP` de esta máquina, con los puertos del registro en lugar de
    /// los suyos: la cabecera es literal —en español, y `LISTENING` se queda en inglés— y las líneas
    /// tienen la forma exacta que imprime. La última, entre corchetes, es de TCPv6: `-p TCP` no la
    /// imprime hoy, pero el mismo formato aparece en cuanto alguien cambie de bandera o de máquina.
    const NETSTAT: &str = "\
Conexiones activas

  Proto  Dirección local          Dirección remota        Estado           PID
  TCP    127.0.0.1:8009         0.0.0.0:0              LISTENING       4321
  TCP    127.0.0.1:8021         0.0.0.0:0              LISTENING       8765
  TCP    127.0.0.1:52000        127.0.0.1:443          ESTABLISHED     9999
  TCP    [::]:8009              [::]:0                 LISTENING       4321
";

    #[test]
    fn el_parseo_de_netstat_encuentra_a_quien_escucha() {
        assert_eq!(pid_en_netstat(NETSTAT, 8009), Some(4321));
        assert_eq!(pid_en_netstat(NETSTAT, 8021), Some(8765), "cada puerto, su proceso");
        // Un puerto que solo aparece conectado, no escuchando, no es de nadie que espere ahí.
        assert_eq!(pid_en_netstat(NETSTAT, 52000), None);
        // Y un puerto que no está, tampoco.
        assert_eq!(pid_en_netstat(NETSTAT, 1111), None);
        // El cotejo es por el puerto entero, no por su cola: `:8021` no ha de valer por `:21`.
        assert_eq!(pid_en_netstat(NETSTAT, 21), None);
        assert_eq!(pid_en_netstat(NETSTAT, 800), None);
        // La cabecera y las líneas cortas se saltan sin romper nada.
        assert_eq!(pid_en_netstat("Proto  Dirección local\n\n", 8009), None);
        assert_eq!(pid_en_netstat("", 8009), None);
    }

    /// ¿`netstat` existe y contesta algo con sentido? Es la única forma de distinguir un `None` de
    /// [`proceso_de_puerto`] que signifique «aquí no hay `netstat`» de uno que signifique «lo hay y
    /// no supe leerlo», que sí sería un fallo nuestro.
    fn netstat_disponible() -> bool {
        std::process::Command::new("netstat")
            .args(["-ano", "-p", "TCP"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("LISTENING"))
    }

    /// `proceso_de_puerto` de verdad: habla con `netstat`, que tarda cientos de milisegundos y puede
    /// no estar en el PATH del proceso hijo. Por eso la prueba **no exige que `netstat` esté**: si no
    /// está, lo dice y se conforma. Pero si está —y aquí está—, un `None` sobre un listener propio ya
    /// no es «no se pudo»: es que no supimos leer su salida, y entonces la prueba ha de caer. Un
    /// listener propio es determinista: el pid ha de ser el nuestro.
    #[test]
    fn el_pid_de_un_puerto_lo_dice_netstat_si_esta() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = l.local_addr().unwrap().port();
        match (proceso_de_puerto(puerto), netstat_disponible()) {
            (Some(pid), _) => assert_eq!(pid, std::process::id(), "el listener es de este mismo proceso"),
            (None, false) => eprintln!("netstat no está en el PATH: no se pudo afirmar el pid de {puerto}"),
            (None, true) => panic!("netstat contesta, pero no supo decir el pid de {puerto}"),
        }
        // Y en un puerto sordo no hay nadie a quien atribuirlo.
        assert_eq!(proceso_de_puerto(PUERTO_SORDO), None);
    }
}
