# Perfil del hub y manifiesto v2 — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Publicar el perfil `jev-hub/0.1` como perfil de System One y subir el manifiesto de capacidad a v2 con `manifest_version`, `namespace`, `publisher` y `requires`, más un digest canónico que no cubra el binding. Es la fase 1 de la spec: desbloquea el enchufe MCP, la suite de conformidad y el índice.

**Architecture:** Los tres campos nuevos son datos del manifiesto; el digest es una función pura sobre la capacidad **ya resuelta** (esquemas incluidos) y sin el bloque `provider`; y lo único que se publica sigue siendo `summary()`, que nunca lleva comando, entorno ni URL. El binding se queda donde está: en el `exec`/`http` local.

**Tech Stack:** Rust (edición del workspace), `serde`/`serde_yaml`/`serde_json`, `jsonschema`, y `sha2` como **única dependencia nueva**. Los tests de integración viven en `src/crates/jevalan-daemon/tests/capabilities.rs` y reutilizan sus helpers (`start`, `start_with`, `Daemon::listing`, `copy_schemas`).

**Spec:** `docs/superpowers/specs/2026-10-10-hub-product-and-standard-design.md`

## Global Constraints

- Repo `E:/workspace/personal/jevalan`. Fuera de él no se toca nada.
- **Una sola dependencia nueva:** `sha2 = "0.10"` en `[workspace.dependencies]` y `sha2.workspace = true` en `src/crates/jevalan-hub`. Cualquier otra es una desviación que hay que justificar.
- `#[serde(deny_unknown_fields)]` se mantiene: cada campo nuevo se declara o el manifiesto se rechaza. Eso es lo que convierte esto en un bump de versión.
- Comentarios y textos en castellano sin acentos, como el resto del repo (mira `capability.rs` antes de escribir).
- Cierre de cada tarea, en este orden: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.
- **Aviso de trabajo en vuelo:** `src/crates/jevalan-daemon/tests/common/mod.rs` y `Cargo.lock` tienen cambios sin commitear (editor de flujos). Reconcilia antes de tocar `mod.rs`, y no lo revientes: si un fixture hay que migrar, hazlo en la tarea que lo provoque, no por barrido.
- Los pasos de commit se ejecutan **cuando el humano autorice commits en este repo**. Pídelo al empezar.

## Review Focus

Cinco condiciones que la spec implica y que ningún test de tarea ejercita por sí sola, de más a menos probable:

1. **Un manifiesto v1** (sin `manifest_version`): rechazado, y el motivo nombra `manifest_version`.
2. **Un manifiesto v2 con `namespace` vacío**: rechazado, y el motivo nombra `namespace`.
3. **`requires.platform: unix` cargado en Windows**: **carga**. La declaración no es una negativa; negarse es decisión del consumidor. Y se ve en la publicación.
4. **`requires.env` nombra una variable que `exec.env` no lista**: el hub inyecta solo `exec.env`. Es la frontera de seguridad y no se relaja.
5. **Estabilidad del digest**: el mismo contenido desde dos directorios distintos da el mismo digest, cambiar `provider` no lo cambia, y cambiar el **contenido** de un esquema sí.

---

## File Structure

| Fichero | Responsabilidad |
| --- | --- |
| `src/crates/jevalan-hub/src/capability.rs` | Manifiesto v2 (campos, validación), `Capability` con los campos nuevos, `dimension` del digest |
| `src/crates/jevalan-hub/Cargo.toml` | `sha2` |
| `Cargo.toml` (workspace) | `sha2` en `[workspace.dependencies]` |
| `src/crates/jevalan-hub/src/lib.rs` | Reexporta lo que necesite el daemon (si hace falta) |
| `src/crates/jevalan-daemon/tests/capabilities.rs` | Tests de integración: rechazo de v1, carga de v2, publicación sin binding |
| `src/crates/jevalan-hub/tests/profile.rs` | Comprueba que el perfil existe y nombra las cinco capas |
| `config/capabilities/tool.risk.yaml`, `config/capabilities/agent.wakeup.yaml` | Manifiestos migrados a v2 |
| `docs/hub-profile.md` | Perfil de una página |
| `docs/superpowers/specs/2026-10-10-hub-product-and-standard-design.md` | Se precisa que el digest cubre la capacidad resuelta |

---

### Task 1: Manifiesto v2 con rechazo explícito del v1

**Files:**
- Modify: `src/crates/jevalan-hub/src/capability.rs` (structs `CapabilityDef`, `Capability`, `CapError`, `parse_capability_with`)
- Modify: `src/crates/jevalan-daemon/tests/capabilities.rs` (tests nuevos)
- Test: `src/crates/jevalan-daemon/tests/capabilities.rs`

**Interfaces:**
- Consumes: nada nuevo.
- Produces:
  - `PublisherDef { repo: String, license: Option<String> }`
  - `RequiresDef { runtime: Option<String>, env: Vec<String>, network: Vec<String>, platform: Platform }` con `Platform { Any, Unix, Windows }`
  - `CapError::BadManifest(String)`
  - `Capability` gana `namespace: String`, `publisher: Option<PublisherDef>`, `requires: RequiresDef`.

- [ ] **Step 1: Write the failing test**

Añadir al final de `src/crates/jevalan-daemon/tests/capabilities.rs` (los helpers `start`, `listing`, `repo_yaml` ya existen arriba):

```rust
/// El minimo que hoy es valido: sirve de base para romperlo campo a campo.
const V1: &str = r#"
version: "1"
description: "prueba"
input_schema: { $file: "schemas/tool.risk.input.json" }
decision_schema: { $file: "schemas/tool.risk.decision.json" }
provider: { id: pega, exec: { command: ["node", "-e", "0"] } }
defaults: { deadline_ms: 1000 }
"#;

fn v2_with(patch: &str) -> String {
    format!(
        r#"
manifest_version: "2"
namespace: io.github.prueba
version: "1"
description: "prueba"
input_schema: {{ $file: "schemas/tool.risk.input.json" }}
decision_schema: {{ $file: "schemas/tool.risk.decision.json" }}
{patch}
provider: {{ id: pega, exec: {{ command: ["node", "-e", "0"] }} }}
defaults: {{ deadline_ms: 1000 }}
"#
    )
}

#[tokio::test]
async fn a_v1_manifest_is_rejected_and_the_reason_names_the_missing_field() {
    let d = start(&[("tool.risk.yaml", V1.to_string())]).await;
    let listing = d.listing().await;
    let reason = listing["invalid"]["tool.risk"].as_str().unwrap_or_default().to_string();
    assert!(reason.contains("manifest_version"), "motivo sin el campo: {reason}");
}

#[tokio::test]
async fn a_v2_manifest_without_namespace_is_rejected() {
    let yaml = v2_with("").replace("namespace: io.github.prueba\n", "");
    let d = start(&[("tool.risk.yaml", yaml)]).await;
    let reason = d.listing().await["invalid"]["tool.risk"].as_str().unwrap_or_default().to_string();
    assert!(reason.contains("namespace"), "motivo sin el campo: {reason}");
}

#[tokio::test]
async fn an_empty_namespace_is_rejected() {
    let d = start(&[("tool.risk.yaml", v2_with("namespace: \"\""))]).await;
    assert!(d.listing().await["invalid"]["tool.risk"].is_string());
}

#[tokio::test]
async fn a_v2_manifest_loads() {
    let d = start(&[("tool.risk.yaml", v2_with("namespace: io.github.prueba"))]).await;
    let listing = d.listing().await;
    assert_eq!(listing["capabilities"]["tool.risk"]["namespace"], "io.github.prueba");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-daemon --test capabilities v1_manifest`
Expected: FAIL — el test de v1 pasa en falso (un v1 hoy no es inválido por `manifest_version`, sino porque no existe el campo: el motivo actual dirá otra cosa) y los tres de v2 fallan porque el campo no existe. Anota **qué** dice cada motivo antes de tocar el código: es el punto de partida del criterio 2.

- [ ] **Step 3: Write minimal implementation**

En `capability.rs`, structs y validación:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublisherDef {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Any,
    Unix,
    Windows,
}

impl Default for Platform {
    fn default() -> Self {
        Self::Any
    }
}

/// Necesidades declaradas, nunca bindings: el comando y las variables efectivas
/// viven en `provider`, que no se publica.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequiresDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
    #[serde(default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub network: Vec<String>,
    #[serde(default)]
    pub platform: Platform,
}
```

En `CapabilityDef` (respetando `deny_unknown_fields`), añadir arriba del todo:

```rust
    manifest_version: String,
    namespace: String,
    #[serde(default)]
    publisher: Option<PublisherDef>,
    #[serde(default)]
    requires: RequiresDef,
```

Añadir la variante de error y su `Display`:

```rust
    BadManifest(String),
```
```rust
            Self::BadManifest(e) => write!(f, "manifiesto inválido: {e}"),
```

Y la validación, justo después de deserializar el `def` y antes de resolver esquemas:

```rust
    if def.manifest_version != "2" {
        return Err(CapError::BadManifest(format!(
            "manifest_version {:?} no soportada: se espera \"2\" (el manifiesto v1 no declara namespace ni requires)",
            def.manifest_version
        )));
    }
    if def.namespace.trim().is_empty() {
        return Err(CapError::BadManifest("namespace es obligatorio y no puede estar vacío".into()));
    }
```

En `Capability`, añadir los tres campos y poblarlos en el `Ok(Capability { .. })` final:

```rust
    pub namespace: String,
    pub publisher: Option<PublisherDef>,
    pub requires: RequiresDef,
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-daemon --test capabilities`
Expected: PASS los cuatro tests nuevos. El resto puede fallar: los fixtures de los tests son v1 y ahora se rechazan — se arreglan en la Task 4. **No** relajes la validación para que pasen.

- [ ] **Step 5: Commit**

```bash
git add src/crates/jevalan-hub/src/capability.rs src/crates/jevalan-daemon/tests/capabilities.rs
git commit -m "subir el manifiesto de capacidad a v2 y rechazar el v1 por su nombre"
```

---

### Task 2: Digest canonico sobre la capacidad resuelta

**Files:**
- Modify: `Cargo.toml` (workspace) y `src/crates/jevalan-hub/Cargo.toml`
- Modify: `src/crates/jevalan-hub/src/capability.rs` (`Capability::digest`)
- Test: `src/crates/jevalan-hub/` (test unitario en el propio modulo, junto a los que ya existan)

**Interfaces:**
- Consumes: `Capability` (Task 1) con sus esquemas **ya resueltos**.
- Produces: `Capability::digest(&self) -> String` (64 caracteres hexadecimales).

**Por que sobre la capacidad resuelta y no sobre el YAML:** si el digest se calcula sobre el texto del manifiesto, dos capacidades con el mismo `$file` y contenido distinto comparten hash, y un indice que fije por digest estaria fijando una referencia, no un contrato.

- [ ] **Step 1: Write the failing test**

En `capability.rs`, un test unitario con los esquemas en linea (sin `$file`, para no depender del disco):

```rust
    fn resolved(namespace: &str, input: Value, provider: ProviderDef) -> Capability {
        Capability::from_parts_for_test(namespace, input, provider)
    }

    #[test]
    fn el_digest_ignora_el_binding_y_sigue_al_contenido() {
        let base = /* arma una Capability valida igual a la del manifiesto de prueba */;
        let otro_provider = /* la misma, con provider.id y command distintos */;
        assert_eq!(base.digest(), otro_provider.digest());
        let otro_esquema = /* la misma, con una propiedad extra en input_schema */;
        assert_ne!(base.digest(), otro_esquema.digest());
        assert_eq!(base.digest().len(), 64);
        assert!(base.digest().chars().all(|c| c.is_ascii_hexdigit()));
    }
```

> El helper `from_parts_for_test` no existe: escribelo como `pub(crate) fn from_parts(..)` en la tarea si el test lo necesita, o construye la `Capability` llamando a `parse_capability` con un YAML inline. **Prefiere `parse_capability`**: prueba mas camino real y no anade superficie publica solo para un test.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-hub digest`
Expected: FAIL — `no method named digest`.

- [ ] **Step 3: Write minimal implementation**

Workspace `Cargo.toml`:

```toml
sha2 = "0.10"
```

`src/crates/jevalan-hub/Cargo.toml`:

```toml
sha2.workspace = true
```

En `capability.rs`:

```rust
/// Forma canonica de lo que identifica al contrato: sin `provider`, porque el
/// binding es local y no puede alterar el hash.
#[derive(Serialize)]
struct Canonical<'a> {
    namespace: &'a str,
    version: &'a str,
    description: &'a str,
    input_schema: &'a Value,
    decision_schema: &'a Value,
    publisher: &'a Option<PublisherDef>,
    requires: &'a RequiresDef,
    deadline_ms: u64,
}
```

```rust
impl Capability {
    /// sha256 en hexadecimal sobre la capacidad resuelta. La forma la fija el
    /// struct, asi que el orden de campos no depende de la maquina.
    pub fn digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let canonical = Canonical {
            namespace: &self.namespace,
            version: &self.version,
            description: &self.description,
            input_schema: &self.input_schema,
            decision_schema: &self.decision_schema,
            publisher: &self.publisher,
            requires: &self.requires,
            deadline_ms: self.deadline_ms,
        };
        let bytes = serde_json::to_vec(&canonical).expect("la forma canonica siempre serializa");
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        format!("{:x}", hasher.finalize())
    }
}
```

`Capability` necesita `deadline_ms` accesible (ya lo tiene) y `publisher`/`requires`/`namespace` (Task 1).

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-hub`
Expected: PASS, incluidos los dos casos de estabilidad (binding aparte, contenido dentro).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml src/crates/jevalan-hub/Cargo.toml src/crates/jevalan-hub/src/capability.rs
git commit -m "identificar una capacidad por su contrato y no por su binding"
```

---

### Task 3: Lo publicado lleva necesidades y digest, y sigue sin llevar binding

**Files:**
- Modify: `src/crates/jevalan-hub/src/capability.rs` (`Capability::summary`)
- Test: `src/crates/jevalan-daemon/tests/capabilities.rs`

**Interfaces:**
- Consumes: `Capability::{namespace, publisher, requires, digest}` (Tasks 1 y 2).
- Produces: `summary()` con las claves `namespace`, `publisher`, `requires`, `digest` ademas de las que ya tenia.

- [ ] **Step 1: Write the failing test**

```rust
#[tokio::test]
async fn lo_publicado_lleva_necesidades_y_digest_y_jamas_el_binding() {
    let yaml = v2_with("namespace: io.github.prueba\nrequires: { runtime: node, env: [CLAVE_X], network: [api.ejemplo.test], platform: unix }");
    let d = start(&[("tool.risk.yaml", yaml)]).await;
    let raw = d.listing().await.to_string();

    let cap = &d.listing().await["capabilities"]["tool.risk"];
    assert_eq!(cap["namespace"], "io.github.prueba");
    assert_eq!(cap["requires"]["env"][0], "CLAVE_X");
    assert_eq!(cap["requires"]["platform"], "unix");
    assert_eq!(cap["digest"].as_str().unwrap().len(), 64);

    for prohibido in ["command", "\"env\":[\"CLAVE_X\"", "http://", "https://"] {
        assert!(!raw.contains(prohibido), "la publicacion filtra {prohibido}");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-daemon --test capabilities publicado`
Expected: FAIL — `namespace`, `requires` y `digest` no estan en `summary()`.

- [ ] **Step 3: Write minimal implementation**

En `summary()`:

```rust
    pub fn summary(&self) -> Value {
        json!({
            "version": self.version,
            "namespace": self.namespace,
            "description": self.description,
            "publisher": self.publisher,
            "requires": self.requires,
            "digest": self.digest(),
            "provider": { "id": self.provider_id, "type": self.provider.kind() },
            "input_schema": self.input_schema,
            "decision_schema": self.decision_schema,
            "defaults": { "deadline_ms": self.deadline_ms },
        })
    }
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-daemon --test capabilities`
Expected: PASS el test nuevo. Si el test de `hub.rs` que ya comprobaba "nada de comando, entorno ni URL" sigue en verde, es que la frontera aguanta con los campos nuevos.

- [ ] **Step 5: Commit**

```bash
git add src/crates/jevalan-hub/src/capability.rs src/crates/jevalan-daemon/tests/capabilities.rs
git commit -m "publicar de una capacidad lo que necesita, no como se la invoca"
```

---

### Task 4: Migrar los manifiestos y los fixtures a v2

**Files:**
- Modify: `config/capabilities/tool.risk.yaml`, `config/capabilities/agent.wakeup.yaml`
- Modify: los fixtures inline que la suite señale (`src/crates/jevalan-daemon/tests/capabilities.rs`, y `tests/common/mod.rs` **solo si hace falta**)

**Interfaces:**
- Consumes: la validacion v2 (Task 1).
- Produces: los dos manifiestos del repo en v2, cargando.

**Aviso:** `tests/common/mod.rs` tiene cambios sin commitear. Lee su diff antes de tocarlo y no lo revientes.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn los_manifiestos_del_repo_declaran_v2_y_namespace() {
    for name in ["tool.risk.yaml", "agent.wakeup.yaml"] {
        let yaml = repo_yaml(name);
        assert!(yaml.contains("manifest_version: \"2\""), "{name} sin v2");
        assert!(yaml.contains("namespace:"), "{name} sin namespace");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-daemon --test capabilities los_manifiestos`
Expected: FAIL — ninguno declara v2.

- [ ] **Step 3: Migrar**

`config/capabilities/tool.risk.yaml` (los demas campos no se tocan):

```yaml
manifest_version: "2"
namespace: io.github.riskaversetech
publisher:
  repo: "https://github.com/RiskAverseTech/toolgate"
requires:
  runtime: node
  env: [TYPESAFE_API_KEY, OPENROUTER_API_KEY]
  network: [api.typesafe.ai, openrouter.ai]
  platform: any
```

`config/capabilities/agent.wakeup.yaml`: como lo sirve un flujo del propio hub, no es publicable y su publicador es local. Declara `namespace: local.jev`, `requires: { runtime: none, platform: any }` y **sin** `publisher` (es opcional, y declarar un repo ajeno seria mentir).

La licencia se copia del repositorio del proyecto, no se inventa: si no la encuentras, deja `license` fuera.

Despues, `cargo test --workspace` y migra **solo** los fixtures que la salida nombre, uno a uno. Cada fixture que cambies, con su motivo.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace`
Expected: todo en verde, incluidos `capability_files_load_and_replay_on_connect` y los de `hub.rs`.

- [ ] **Step 5: Commit**

```bash
git add capabilities src/crates/jevalan-daemon/tests
git commit -m "migrar los manifiestos del repo a v2 con su namespace y sus necesidades"
```

---

### Task 5: El perfil de una pagina

**Files:**
- Create: `docs/hub-profile.md`
- Create: `src/crates/jevalan-hub/tests/profile.rs`

**Interfaces:**
- Consumes: nada.
- Produces: el documento que publica el perfil, y un test que impide que se le caiga una capa.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-hub/tests/profile.rs
use std::path::PathBuf;

fn profile() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/hub-profile.md");
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn el_perfil_nombra_una_estandar_por_capa_y_cabe_en_una_pagina() {
    let t = profile();
    for capa in ["Transporte", "Clasificador", "Envoltura", "Tipado", "Traza"] {
        assert!(t.contains(capa), "el perfil no nombra la capa {capa}");
    }
    for estandar in ["MCP", "System One", "jev-hub/0.1", "JSON Schema", "OpenTelemetry"] {
        assert!(t.contains(estandar), "el perfil no nombra el estandar {estandar}");
    }
    assert!(t.contains("abstain"), "el perfil no menciona la abstencion");
    assert!(t.lines().count() <= 100, "el perfil dejo de ser una pagina");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-hub --test profile`
Expected: FAIL — no existe `docs/hub-profile.md`.

- [ ] **Step 3: Write the profile**

Una pagina, cinco filas: **Transporte** → MCP hacia el host; **Clasificador** → System One `POST /v1/systemone`; **Envoltura** → `jev-hub/0.1` con `status` (`ok`/`abstain`/`error`), `decision` opaca por capacidad, `provider` y `trace`; **Tipado** → JSON Schema por capacidad, version semver; **Traza** → convenciones GenAI de OpenTelemetry. Mas tres parrafos cortos: que la abtencion es de primera clase y nunca es permiso; que el manifiesto declara necesidades y el consumidor pone el binding; y que el contrato cubre decisiones, nunca efectos. Cierra con lo que queda fuera (registro remoto, federacion, firma).

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-hub --test profile && cargo test --workspace`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add docs/hub-profile.md src/crates/jevalan-hub/tests/profile.rs
git commit -m "publicar el perfil de una pagina y no dejar que pierda una capa"
```

---

## Self-Review

**1. Cobertura de la spec**

| Seccion de la spec | Tarea |
| --- | --- |
| §4.1 perfil como perfil de System One | Task 5 |
| §4.2 manifiesto v2 con namespace, publisher, requires y digest sin binding | Tasks 1, 2 y 4 |
| §4.2 el binding es local | Tasks 3 y 4 (test de filtrado) |
| §4.3 abtencion de primera clase | Task 5 (declarada en el perfil; su comportamiento ya lo cubren los tests de `hub.rs`) |
| §4.4 y §4.5 (enchufe MCP, proveedor TS) | **Fuera**: fases 2 y un no-goal con disparador |
| §5 suite de conformidad, §6 indice | **Fuera**: fases 3 y 4 |
| §7 criterios 1, 2 y 3 | Criterio 2 → Task 1; criterio 3 → Task 2; criterio 1 → Task 5 |
| §7 criterios 4 a 7 | Fases 2 a 4 |

**2. Barrido de marcadores:** los cuatro bloques `/* arma una Capability valida */` del Step 1 de la Task 2 son comentarios de instruccion, no codigo a medias: el paso siguiente dice explicitamente que se construya llamando a `parse_capability` con un YAML inline. Si al escribirlo prefieres un helper, anadelo con `pub(crate)` y dilo en el commit.

**3. Consistencia de nombres:** `manifest_version`, `namespace`, `publisher`, `requires`, `RequiresDef`, `PublisherDef`, `Platform`, `CapError::BadManifest`, `Capability::digest` se usan igual en las cinco tareas. `summary()` es el unico punto de publicacion, y sigue siendo el unico.

**4. Review Focus:** los cinco casos tienen test y tarea — v1 rechazado por nombre (Task 1), namespace ausente y vacio (Task 1), `platform: unix` cargando en Windows (Task 1 lo carga y Task 3 lo publica), `requires.env` sin `exec.env` (Task 3, la publicacion no filtra el valor usado), y estabilidad del digest (Task 2).

**Dependencia con trabajo en vuelo:** `tests/common/mod.rs` esta modificado sin commitear. Si su diff toca los fixtures de capacidades, la Task 4 se hace despues de reconciliarlo, no antes.
