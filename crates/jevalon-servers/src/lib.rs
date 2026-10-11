//! Servidores de modelos locales: qué existe, cómo se arranca y con qué config corre el daemon.
//! Lógica pura y sin UI: la TUI y el subcomando `jevalon servers` la usan por igual.

pub mod proceso;
pub mod registro;

pub use proceso::{Estado, borrar_pid, escribir_pid, estado, pid_de, pid_vivo, proceso_de_puerto, puerto_contesta};
pub use registro::{Registro, Servidor, dir_pids, escribir, leer, ruta_por_defecto};
