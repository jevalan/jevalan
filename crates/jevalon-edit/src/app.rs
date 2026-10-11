//! Estado del editor: el foco, el documento abierto, su grafo y lo que se está confirmando.

use crate::edicion::Borrador;
use crate::grafo::Grafo;
use crate::inspector::{Fila, Inspector};
use crate::telemetria::Telemetria;
use crate::vista;
use jevalon_flow::NodeDef;
use jevalon_tui::widgets::flow_graph::FlowGraph;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use std::time::Instant;

/// Las tres zonas de la pantalla, en el orden en que las recorre `tab`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foco {
    Grafo,
    Inspector,
    Banda,
}

/// Lo que el editor está pidiendo confirmar.
#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    /// Salir con cambios sin guardar.
    Salir,
}

/// El estado entero del editor.
pub struct App {
    pub borrador: Borrador,
    pub grafo: Grafo,
    pub inspector: Inspector,
    pub telemetria: Telemetria,
    /// El pintor del grafo, que se reutiliza tal cual del dashboard.
    pub pintor: FlowGraph,
    pub foco: Foco,
    pub aviso: Option<Aviso>,
    /// Aviso efímero de la banda inferior.
    pub aviso_banda: Option<String>,
    pub salir: bool,
    pub redibujar: bool,
    pub ahora: Instant,
}

impl App {
    /// Arma el editor con el documento ya abierto y su telemetría.
    pub fn nuevo(mut borrador: Borrador, telemetria: Telemetria) -> Self {
        borrador.revisar();
        let mut grafo = Grafo::nuevo();
        grafo.rehacer(&borrador.nombre(), borrador.doc.def());
        Self {
            borrador,
            grafo,
            inspector: Inspector::nuevo(),
            telemetria,
            pintor: FlowGraph::new(),
            foco: Foco::Grafo,
            aviso: None,
            aviso_banda: None,
            salir: false,
            redibujar: true,
            ahora: Instant::now(),
        }
    }

    /// El nombre y la definición del nodo seleccionado, si la parada es un nodo.
    pub fn nodo(&self) -> Option<(&str, &NodeDef)> {
        let nombre = self.grafo.nodo()?;
        self.borrador.doc.def().nodes.get(nombre).map(|d| (nombre, d))
    }

    /// Las filas del inspector para el nodo seleccionado.
    pub fn filas(&self) -> Vec<Fila> {
        self.nodo().map_or_else(Vec::new, |(_, d)| crate::inspector::filas(d))
    }

    /// Rehace el grafo con el borrador y ajusta el cursor del inspector.
    pub fn rehacer(&mut self) {
        self.grafo.rehacer(&self.borrador.nombre(), self.borrador.doc.def());
        self.inspector.ajustar(self.filas().len());
        self.redibujar = true;
    }

    /// Una tecla. Las teclas de la casa valen desde cualquier zona, como en la TUI.
    pub fn tecla(&mut self, k: KeyEvent) {
        if !matches!(k.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }
        self.redibujar = true;
        if self.aviso.is_some() {
            return self.confirmar(k.code);
        }
        match k.code {
            KeyCode::Char('q') => return self.pedir_salir(),
            KeyCode::Tab => return self.cambiar_foco(),
            _ => {}
        }
        match self.foco {
            Foco::Grafo => self.tecla_grafo(k.code),
            Foco::Inspector => self.tecla_inspector(k.code),
            Foco::Banda => {}
        }
    }

    /// `tab` recorre las tres zonas: grafo, inspector y banda.
    fn cambiar_foco(&mut self) {
        self.foco = match self.foco {
            Foco::Grafo => Foco::Inspector,
            Foco::Inspector => Foco::Banda,
            Foco::Banda => Foco::Grafo,
        };
    }

    /// En el grafo, las flechas mueven la selección por nodos y por aristas.
    fn tecla_grafo(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => self.grafo.siguiente(),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => self.grafo.anterior(),
            _ => {}
        }
        self.inspector.ajustar(self.filas().len());
    }

    /// En el inspector, las flechas recorren sus filas.
    fn tecla_inspector(&mut self, code: KeyCode) {
        let filas = self.filas().len();
        match code {
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => self.inspector.bajar(filas),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => self.inspector.subir(),
            _ => {}
        }
    }

    /// `q`: se sale, avisando si hay cambios sin guardar (D5).
    fn pedir_salir(&mut self) {
        let hay_cambios = !self.borrador.doc.cambios().vacio() && self.borrador.doc.solo_lectura().is_none();
        if hay_cambios {
            self.aviso = Some(Aviso::Salir);
        } else {
            self.salir = true;
        }
    }

    /// Una tecla con confirmación pendiente: `enter` o `s` confirman, cualquier otra se queda.
    fn confirmar(&mut self, code: KeyCode) {
        match (self.aviso.take(), code) {
            (Some(Aviso::Salir), KeyCode::Enter | KeyCode::Char('s')) => self.salir = true,
            (aviso, _) => self.aviso = aviso,
        }
    }

    /// Recoge lo que llegue del bus y, si el catálogo de backends cambió, revalida.
    pub fn latir(&mut self) {
        self.ahora = Instant::now();
        let antes = self.telemetria.backends.clone();
        if self.telemetria.latir(self.ahora) {
            self.redibujar = true;
            if self.telemetria.backends != antes {
                self.borrador.catalogo(self.telemetria.backends.clone(), "ollama".into());
                self.borrador.revisar();
            }
        }
    }

    /// Pinta la pantalla entera.
    pub fn draw(&mut self, f: &mut Frame) {
        self.redibujar = false;
        vista::dibujar(f, self);
    }
}

// crates/jevalon-edit/src/app.rs — al final del fichero (las pruebas de la pantalla van aquí: usan el editor entero)
#[cfg(test)]
mod tests {
    use super::*;
    use crate::documento::Documento;
    use crate::grafo::Parada;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyModifiers;
    use std::path::PathBuf;

    const LOCAL: &str = include_str!("../../../flows/tool-risk-local.yaml");

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            // Cada directorio necesita nombre propio: las pruebas corren en paralelo y comparten
            // `temp_dir()`; con un nombre fijo, el `remove_dir_all` de una borra el de otra.
            static SIGUIENTE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let unico = SIGUIENTE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nombre = format!("jevalon-app-{}-{}", std::process::id(), crate::documento::huella(&unico.to_string()));
            let dir = std::env::temp_dir().join(nombre);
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

    /// Un editor con el flujo local abierto y sin bus.
    fn editor(texto: &str) -> (Tmp, App) {
        let tmp = Tmp::new();
        let ruta = tmp.put("tool-risk-local.yaml", texto);
        let mut borrador = Borrador::nuevo(Documento::abrir(&ruta).unwrap());
        borrador.catalogo(vec!["kev".into()], "kev".into());
        (tmp, App::nuevo(borrador, Telemetria::apagada("tool-risk-local")))
    }

    fn pinta(app: &mut App, ancho: u16, alto: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(ancho, alto)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        terminal.backend().to_string()
    }

    fn tecla(app: &mut App, code: KeyCode) {
        app.tecla(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn la_cabecera_y_la_banda_cuentan_el_borrador() {
        let (_tmp, mut app) = editor(LOCAL);
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("flujo: tool-risk-local"), "{texto}");
        assert!(texto.contains("sin cambios"), "{texto}");
        assert!(texto.contains("válido · 3 nodos · borrador sin publicar · sin telemetría"), "{texto}");
    }

    #[test]
    fn el_cursor_del_grafo_recorre_nodos_y_puertos() {
        let (_tmp, mut app) = editor(LOCAL);
        assert_eq!(app.grafo.parada(), Some(&Parada::Nodo("rm_root".into())));
        tecla(&mut app, KeyCode::Right);
        assert_eq!(app.grafo.puerto(), Some(("rm_root", "true")));
        // El inspector sigue mirando el mismo nodo, porque la parada es un puerto suyo.
        assert_eq!(app.nodo().map(|(n, _)| n), Some("rm_root"));
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("puerto rm_root.true"), "{texto}");
        assert!(texto.contains("nodo: rm_root (rule)"), "{texto}");
    }

    #[test]
    fn el_inspector_muestra_las_preguntas_y_las_reglas_de_un_batch() {
        let (_tmp, mut app) = editor(LOCAL);
        for _ in 0..64 {
            if app.grafo.parada() == Some(&Parada::Nodo("risks".into())) {
                break;
            }
            tecla(&mut app, KeyCode::Right);
        }
        let texto = pinta(&mut app, 110, 30);
        assert!(texto.contains("nodo: risks (batch)"), "{texto}");
        assert!(texto.contains("preguntas destructive · exfiltration · privilege · secret_exposure"), "{texto}");
        assert!(texto.contains("route 2 reglas · else: allow · error: ask_error"), "{texto}");
    }

    #[test]
    fn un_terminal_pequeño_avisa_y_no_pinta_nada_mas() {
        let (_tmp, mut app) = editor(LOCAL);
        let texto = pinta(&mut app, 40, 10);
        assert!(texto.contains("terminal demasiado pequeño"), "{texto}");
        assert!(!texto.contains("tool-risk-local"), "{texto}");
    }

    #[test]
    fn un_yaml_ilegible_se_abre_en_solo_lectura_y_sin_grafo_fantasma() {
        let (_tmp, mut app) = editor("start: [esto no es un flujo");
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("solo lectura: el YAML no parsea"), "{texto}");
        assert!(texto.contains("sin grafo que pintar"), "{texto}");
    }

    #[test]
    fn la_tab_recorre_las_tres_zonas() {
        let (_tmp, mut app) = editor(LOCAL);
        assert_eq!(app.foco, Foco::Grafo);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Inspector);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Banda);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Grafo);
    }

    #[test]
    fn la_q_sale_cuando_no_hay_nada_sin_guardar() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Char('q'));
        assert!(app.salir && app.aviso.is_none());
    }
}
