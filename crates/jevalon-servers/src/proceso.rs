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
    ///
    /// El `pid` viaja en 0 mientras no se averigüe: saber cuál es el ajeno pide `netstat` o
    /// `Get-NetTCPConnection`, y para decidir —no es nuestro, no se toca— no hace falta.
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
