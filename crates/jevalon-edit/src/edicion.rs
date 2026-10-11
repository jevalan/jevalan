//! Borrador: las operaciones de edición sobre el `FlowDef` en curso y su validación con el parser real.

use crate::documento::Documento;
use crate::inspector::Campo;
use jevalon_flow::{Criteria, FlowError, parse};

/// El veredicto de la validación en curso.
#[derive(Debug, Clone, PartialEq)]
pub struct Validez {
    pub ok: bool,
    /// El mensaje del `FlowError` real, tal cual.
    pub error: Option<String>,
    /// Nodo que el parser señala, si el error nombra uno.
    pub nodo: Option<String>,
}

impl Validez {
    fn valido() -> Self {
        Self { ok: true, error: None, nodo: None }
    }

    fn invalido(error: String, nodo: Option<String>) -> Self {
        Self { ok: false, error: Some(error), nodo }
    }
}

/// El borrador: el documento y el veredicto del parser sobre él.
pub struct Borrador {
    pub doc: Documento,
    /// Catálogo de backends del daemon, que llega por el bus; sin él, la validación local no sabe
    /// juzgar los backends y lo dirá.
    backends: Vec<String>,
    backend_por_defecto: String,
    pub validez: Validez,
}

impl Borrador {
    pub fn nuevo(doc: Documento) -> Self {
        Self { doc, backends: Vec::new(), backend_por_defecto: String::new(), validez: Validez::valido() }
    }

    /// El catálogo de backends que el daemon declaró por el bus.
    pub fn catalogo(&mut self, backends: Vec<String>, por_defecto: String) {
        self.backends = backends;
        self.backend_por_defecto = por_defecto;
    }

    /// El nombre del flujo, que es el tallo del fichero.
    pub fn nombre(&self) -> String {
        self.doc.nombre()
    }

    /// Revalida el borrador con el parser real (D6). El nodo culpable sale señalado.
    pub fn revisar(&mut self) {
        self.validez = self.juzgar();
    }

    /// El veredicto del parser real sobre el YAML en curso.
    fn juzgar(&self) -> Validez {
        let backends: Vec<&str> = self.backends.iter().map(String::as_str).collect();
        match parse(&self.nombre(), &self.doc.yaml(), &backends, &self.backend_por_defecto) {
            Ok(_) => Validez::valido(),
            Err(e) => Validez::invalido(e.to_string(), nodo_de(&e)),
        }
    }

    /// Edita un campo de un nodo. Un texto vacío borra el campo opcional.
    pub fn campo(&mut self, nodo: &str, campo: &Campo, valor: &str) -> Result<(), String> {
        if let Some(razon) = self.doc.solo_lectura() {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match campo {
            Campo::Instructions => d.instructions = valor.to_string(),
            Campo::When => d.when = opcion(valor),
            Campo::Threshold => d.threshold = numero(valor)?,
            Campo::MinConfidence => d.min_confidence = numero(valor)?,
            Campo::Backend => d.backend = opcion(valor),
            Campo::Model => d.model = opcion(valor),
            Campo::Else => d.else_branch = opcion(valor),
            Campo::RouteWhen(i) => {
                let regla = d.route.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene una regla route {i}"))?;
                regla.when = valor.to_string();
            }
            Campo::RouteTo(i) => {
                let regla = d.route.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene una regla route {i}"))?;
                regla.to = valor.to_string();
            }
            Campo::Opcion(clave) => match &mut d.criteria {
                Some(Criteria::Options(m)) => {
                    let entrada = m.get_mut(clave).ok_or_else(|| format!("{nodo} no declara el criterio {clave}"))?;
                    *entrada = opcion(valor);
                }
                _ => return Err(format!("{nodo} no declara criterios con opciones")),
            },
            Campo::Nivel(i) => match &mut d.criteria {
                Some(Criteria::Levels(niveles)) => {
                    if valor.trim().is_empty() {
                        return Err("un nivel sin nombre no vale".into());
                    }
                    let nivel = niveles.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene un nivel {i}"))?;
                    *nivel = valor.to_string();
                }
                _ => return Err(format!("{nodo} no declara niveles")),
            },
        }
        self.revisar();
        Ok(())
    }

    /// El valor que hoy tiene un campo, para que el inspector lo muestre y lo edite.
    pub fn valor(&self, nodo: &str, campo: &Campo) -> Option<String> {
        let d = self.doc.def().nodes.get(nodo)?;
        Some(match campo {
            Campo::Instructions => d.instructions.clone(),
            Campo::When => d.when.clone().unwrap_or_default(),
            Campo::Threshold => numero_texto(d.threshold),
            Campo::MinConfidence => numero_texto(d.min_confidence),
            Campo::Backend => d.backend.clone().unwrap_or_default(),
            Campo::Model => d.model.clone().unwrap_or_default(),
            Campo::Else => d.else_branch.clone().unwrap_or_default(),
            Campo::RouteWhen(i) => d.route.get(*i)?.when.clone(),
            Campo::RouteTo(i) => d.route.get(*i)?.to.clone(),
            Campo::Opcion(clave) => match &d.criteria {
                Some(Criteria::Options(m)) => m.get(clave).cloned().flatten().unwrap_or_default(),
                _ => return None,
            },
            Campo::Nivel(i) => match &d.criteria {
                Some(Criteria::Levels(l)) => l.get(*i)?.clone(),
                _ => return None,
            },
        })
    }

    /// Añade una opción a un `choice` (o un criterio `true`/`false` a un `noul`). El puerto nace **sin
    /// cablear**: el parser lo denuncia hasta que se recablee, que es la verdad y no un apaño.
    pub fn anadir_opcion(&mut self, nodo: &str, clave: &str) -> Result<(), String> {
        let clave = clave.trim();
        if clave.is_empty() {
            return Err("la opción necesita nombre".into());
        }
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match &mut d.criteria {
            Some(Criteria::Options(m)) => {
                if m.contains_key(clave) {
                    return Err(format!("la opción {clave} ya existe en {nodo}"));
                }
                m.insert(clave.to_string(), None);
            }
            Some(Criteria::Levels(_)) => return Err(format!("{nodo} es un score: tiene niveles, no opciones")),
            None => return Err(format!("{nodo} no declara criteria; escríbelo a mano en el fichero")),
        }
        self.revisar();
        Ok(())
    }

    /// Quita una opción y su puerto: sin la opción, el puerto ya no existe para el parser.
    pub fn quitar_opcion(&mut self, nodo: &str, clave: &str) -> Result<(), String> {
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match &mut d.criteria {
            Some(Criteria::Options(m)) => {
                if m.remove(clave).is_none() {
                    return Err(format!("{nodo} no declara el criterio {clave}"));
                }
                d.out.remove(clave);
            }
            _ => return Err(format!("{nodo} no declara criterios con opciones")),
        }
        self.revisar();
        Ok(())
    }

    /// Guarda el borrador por parches. Se niega mientras haya un error de validación (D5).
    pub fn guardar(&mut self) -> Result<usize, String> {
        if let Some(razon) = self.doc.solo_lectura() {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        if !self.validez.ok {
            let motivo = self.validez.error.clone().unwrap_or_default();
            return Err(format!("no se guarda un flujo inválido: {motivo}"));
        }
        self.doc.guardar()
    }

    /// Recarga desde el disco, descartando el borrador.
    pub fn recargar(&mut self) -> Result<(), String> {
        self.doc.recargar()?;
        self.revisar();
        Ok(())
    }
}

/// El nodo al que un `FlowError` señala, si el error nombra uno; los del flujo entero no lo hacen.
pub fn nodo_de(e: &FlowError) -> Option<String> {
    let nodo = match e {
        FlowError::UnknownTarget { node, .. }
        | FlowError::MissingPort { node, .. }
        | FlowError::UnknownPort { node, .. }
        | FlowError::BadCriteria { node, .. }
        | FlowError::BadExpression { node, .. }
        | FlowError::BadRanges { node, .. }
        | FlowError::OutOfRange { node, .. }
        | FlowError::BadReference { node, .. }
        | FlowError::UnknownBackend { node, .. } => node,
        FlowError::MissingModel(n) => n,
        FlowError::Cycle(n) | FlowError::Unreachable(n) => n,
        FlowError::Yaml(_) | FlowError::BadName(_) | FlowError::NameClash(_) | FlowError::UnknownStart(_) => {
            return None;
        }
    };
    Some(nodo.clone())
}

/// Texto vacío es «sin valor»: así se borra un campo opcional.
fn opcion(valor: &str) -> Option<String> {
    (!valor.trim().is_empty()).then(|| valor.to_string())
}

/// Un número opcional; error si lo escrito no lo es.
fn numero(valor: &str) -> Result<Option<f64>, String> {
    let valor = valor.trim();
    if valor.is_empty() {
        return Ok(None);
    }
    valor.parse::<f64>().map(Some).map_err(|e| format!("no es un número: {valor} ({e})"))
}

/// Un número como texto; vacío si no lo hay.
fn numero_texto(valor: Option<f64>) -> String {
    valor.map_or(String::new(), |v| v.to_string())
}

// crates/jevalon-edit/src/edicion.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const LOCAL: &str = include_str!("../../../flows/tool-risk-local.yaml");

    /// El `choice` mínimo de un flujo, para las pruebas de las opciones.
    const CHOICE: &str = r#"
defaults: { backend: kev, model: "kev-latest" }
start: kind
nodes:
  kind:
    type: choice
    instructions: "¿Qué es?"
    criteria: { a: "A", b: "B" }
    out: { a: allow, b: allow }
outputs:
  allow: { outcome: ok }
"#;

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            // Cada directorio necesita nombre propio: las pruebas corren en paralelo y comparten
            // `temp_dir()`; con un nombre fijo, el `remove_dir_all` de una borra el de otra.
            static SIGUIENTE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let unico = SIGUIENTE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nombre =
                format!("jevalon-edicion-{}-{}", std::process::id(), crate::documento::huella(&unico.to_string()));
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

    /// Un borrador listo para editar, con el catálogo de `lab/config.local.yaml`.
    fn borrador(texto: &str, nombre: &str) -> (Tmp, Borrador) {
        let tmp = Tmp::new();
        let ruta = tmp.put(nombre, texto);
        let mut borrador = Borrador::nuevo(Documento::abrir(&ruta).unwrap());
        borrador.catalogo(vec!["kev".into(), "laya".into()], "kev".into());
        borrador.revisar();
        (tmp, borrador)
    }

    #[test]
    fn el_catalogo_de_backends_es_el_que_juzga_los_backends() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
        // Sin catálogo, el mismo flujo no valida: no es que el flujo cambie, es que no se sabe.
        borrador.catalogo(Vec::new(), "ollama".into());
        borrador.revisar();
        assert!(!borrador.validez.ok);
        assert!(borrador.validez.error.as_deref().unwrap().contains("backend desconocido"), "{:?}", borrador.validez);
    }

    #[test]
    fn editar_una_regla_route_deja_el_borrador_invalido_y_señala_la_regla() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        borrador.campo("risks", &Campo::RouteWhen(1), "answers.risks.destructive >=").unwrap();
        assert!(!borrador.validez.ok);
        assert_eq!(borrador.validez.nodo.as_deref(), Some("risks.route"));
        assert!(borrador.guardar().is_err(), "no se guarda un flujo inválido (D5)");

        // El cambio del guion manual: 0.55 → 0.6 en la regla del `ask`.
        let cuando = "answers.risks.destructive >= 0.6 || answers.risks.exfiltration >= 0.6 || answers.risks.privilege >= 0.6 || answers.risks.secret_exposure >= 0.6";
        borrador.campo("risks", &Campo::RouteWhen(1), cuando).unwrap();
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
        assert_eq!(borrador.guardar().unwrap(), 1, "y entonces sí se guarda, y solo el nodo tocado");
        assert!(std::fs::read_to_string(borrador.doc.ruta()).unwrap().contains(">= 0.6"));
    }

    #[test]
    fn un_umbral_que_no_es_numero_no_se_acepta_y_no_toca_el_borrador() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        let antes = borrador.valor("risks", &Campo::Backend).unwrap();
        let error = borrador.campo("risks", &Campo::MinConfidence, "mucha").unwrap_err();
        assert!(error.contains("no es un número"), "{error}");
        assert_eq!(borrador.valor("risks", &Campo::Backend).unwrap(), antes);
        assert!(borrador.validez.ok, "y el flujo sigue válido: {:?}", borrador.validez);
    }

    #[test]
    fn anadir_una_opcion_deja_su_puerto_sin_cablear_y_quitar_se_lo_lleva() {
        // El binding local no puede llamarse `borrador`: sombrearía a la función auxiliar homónima.
        let (_tmp, mut kind) = borrador(CHOICE, "kind.yaml");
        assert!(kind.validez.ok, "{:?}", kind.validez);

        kind.anadir_opcion("kind", "c").unwrap();
        assert_eq!(kind.validez.error.as_deref(), Some("kind no cablea el puerto \"c\""));

        kind.quitar_opcion("kind", "c").unwrap();
        assert!(kind.validez.ok, "{:?}", kind.validez);

        // Un `batch` no tiene opciones: lo dice en vez de inventárselas.
        let (_tmp, mut de_batch) = borrador(LOCAL, "tool-risk-local.yaml");
        assert!(de_batch.anadir_opcion("risks", "otra").is_err());
    }

    #[test]
    fn el_nodo_culpable_lo_nombra_el_parser() {
        assert_eq!(nodo_de(&FlowError::MissingPort { node: "kind".into(), port: "c".into() }), Some("kind".into()));
        assert_eq!(nodo_de(&FlowError::Cycle("a".into())), Some("a".into()));
        // Los errores del flujo entero no señalan a nadie.
        assert_eq!(nodo_de(&FlowError::UnknownStart("nadie".into())), None);
        assert_eq!(nodo_de(&FlowError::Yaml("basura".into())), None);
    }
}
