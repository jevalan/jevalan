# Dashboard de terminal en Rust — Diseño

Fecha: 2026-10-07
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-05-10-jevalon-design.md` (Hito 1), `2026-05-11-tui-architecture-design.md`,
`2026-05-11-topology-view-design.md` (versión Go, sustituida por esta)

## 1. Contexto y propósito

jevalon se reescribe entero en **Rust**. El código Go actual es un arranque
temprano y sirve solo como **referencia** (ideas, contratos, casos de test); no
se conserva. Motivo: las librerías TUI de Go (Charm) se quedan cortas en lo
visual; el ecosistema `ratatui` (en particular `rataflow` para grafos de nodos)
no tiene equivalente en Go.

La reescritura se trocea en sub‑proyectos, cada uno con su spec y su plan. Este
es el **primero**: **shell de la TUI + dashboard + topología animada**,
alimentado por un **generador de trazas falsas**. El núcleo real (pipeline,
hooks, motores) y el daemon en red llegan después y se enchufan sin tocar la TUI.

**Prioridades del dashboard (en orden):**
1. **Escaparate** — que impresione: la topología animada es la protagonista.
2. **Monitorización en vivo** — de un vistazo: ritmo, veredictos, motores.
3. **Depuración de trazas** — abrir una petición y ver su línea de tiempo.

**Parado:** la GUI web (`web/`, `internal/web`) y el SDK TS. No se trabaja en
ellos en este sub‑proyecto. El código Go **no se toca** en este sub‑proyecto.

## 2. Estructura

Workspace Cargo en la raíz del repo, conviviendo con el Go:

```
Cargo.toml                      # [workspace] members = ["crates/*"]
crates/
├─ jevalon-events/              # contrato de eventos (compartido con el daemon futuro)
│  └─ src/lib.rs
├─ jevalon-tui/                 # librería de la TUI
│  └─ src/
│     ├─ lib.rs
│     ├─ app.rs                 # estado App, enum Msg, bucle, pila de pantallas
│     ├─ screen.rs              # trait Screen, Nav, KeyHint
│     ├─ theme.rs               # paleta y estilos (única fuente de colores)
│     ├─ store.rs               # trazas + métricas (puro)
│     ├─ fake.rs                # generador de trazas falsas
│     ├─ fx.rs                  # FxMode + Cue → efectos tachyonfx
│     ├─ topology/
│     │  ├─ mod.rs
│     │  ├─ model.rs            # nodos, aristas, paquetes (puro)
│     │  ├─ reducer.rs          # reduce / tick (puro)
│     │  └─ layout.rs           # posiciones (puro)
│     ├─ widgets/
│     │  ├─ topology.rs         # dibujo del grafo (rataflow o plan B)
│     │  ├─ metrics.rs          # barra de métricas
│     │  └─ feed.rs             # feed de decisiones
│     └─ screens/
│        ├─ dashboard.rs
│        └─ trace.rs
└─ jevalon/                     # binario
   └─ src/main.rs               # `jevalon tui --fake [--fx ...] [--fake-rate N] [--fake-seed N]`
```

**Dependencias:** `ratatui` 0.30, `crossterm`, `rataflow` 0.1, `tachyonfx`,
`serde` + `serde_json`, `clap` (derive), `rand` (generador con semilla); en
desarrollo, `insta` (snapshots del render).

**Reglas de frontera (obligatorias):**
- `topology/`, `store.rs` y la parte pura de `fake.rs` **no importan `ratatui`,
  `crossterm`, `rataflow` ni `tachyonfx`**.
- Los widgets solo dibujan lo que reciben; no guardan estado de dominio.
- La TUI recibe datos **solo** por un `std::sync::mpsc::Receiver<Event>`. No
  sabe quién produce los eventos. No hay trait de "fuente de datos".
- El tiempo se pasa siempre como parámetro (`now: Instant`) a la lógica pura;
  nada puro llama a `Instant::now()`.

**Configuración en este sub‑proyecto:** solo `--fx` / `JEVALON_FX`,
`--fake-rate`, `--fake-seed`. El `config.yaml` llega con el núcleo.

## 3. Contrato de eventos (`jevalon-events`)

Mismo JSON que el daemon Go (envelope v1):

```json
{ "v": 1, "id": "…", "ts": "RFC3339", "trace_id": "…", "seq": 7,
  "type": "DECISION_MADE", "source": "pipeline",
  "payload": { "verdict": "allow", "confidence": 0.85, "stops_at": "", "route": "code-edit" } }
```

- `Event { v: u32, id: String, ts: String (RFC3339), trace_id: String, seq: u64, source: String, kind: EventKind }`.
- `EventKind` es un enum serde **adyacentemente etiquetado**
  (`#[serde(tag = "type", content = "payload")]`, nombres `SCREAMING_SNAKE_CASE`)
  y se aplana en `Event`, de modo que el JSON resultante es exactamente el de
  arriba.
- Variantes y payloads (campos y nombres JSON idénticos a `internal/events/event.go`):

| `type` | payload |
|---|---|
| `REQUEST_RECEIVED` | `endpoint: String`, `client: String` |
| `HOOK_START` | `hook: String`, `input_digest: String` |
| `ROUTED` | `target: String`, `reason: String` |
| `CONFIDENCE_SCORE` | `hook: String`, `score: f64` |
| `HOOK_END` | `hook: String`, `verdict: Verdict`, `duration_ms: i64` |
| `ENGINE_REQUEST` | `engine: String`, `hook: String` |
| `ENGINE_RESPONSE` | `engine: String`, `hook: String`, `ok: bool`, `duration_ms: i64` |
| `DECISION_MADE` | `verdict: Verdict`, `confidence: f64`, `stops_at: String`, `route: Option<String>` (omitido si `None`) |
| `ERROR` | `stage: String`, `message: String` |
| `LAGGED` | `dropped: i64` |

- `Verdict` = `allow | deny | abstain` (minúsculas en JSON).
- **Fixtures:** `schema/fixtures/` hoy solo tiene `decision_made.json`. Se añade
  **un fixture por tipo** (`request_received.json`, `hook_start.json`, …) con el
  mismo formato. Test: cada fixture deserializa y la re‑serialización es
  equivalente (comparando como `serde_json::Value`).
- Un evento con `type` desconocido o payload malformado **falla al
  deserializar**; quien lo reciba decide qué hacer (ver §8).

## 4. Generador falso (`fake.rs`)

- **Parte pura:** `fn trace(rng: &mut impl Rng, clients: &Clients, trace_id) -> Vec<(Duration, Event)>`.
  Devuelve una traza completa, cada evento con su desfase desde el inicio de la
  traza. Determinista dada la semilla.
- **Forma de una traza:** `REQUEST_RECEIVED` → por cada hook en orden
  (`is-malicious`, `jev-skill-router`, `jev-belay`): `HOOK_START`, opcionalmente
  una escalada (`ENGINE_REQUEST` → `ENGINE_RESPONSE`), `CONFIDENCE_SCORE`,
  `HOOK_END`; el router añade `ROUTED` → `DECISION_MADE`. `seq` empieza en 1 y
  crece de uno en uno dentro de la traza.
- **Motores:** `is-malicious` escala a `jev`; `jev-skill-router` y `jev-belay`
  escalan a `laya` (como `daemon.BuildPipeline` en Go).
- **Escenarios obligatorios** (para que se vea todo el diseño):
  - ~10 % de trazas con `deny` en `is-malicious`: tras su `HOOK_END` no hay más
    hooks; `DECISION_MADE{verdict: deny, stops_at: "is-malicious"}`.
  - Escaladas con latencia 50–700 ms; ~5 % con `ok: false` (timeout), seguidas de
    `ERROR{stage: <hook>}` y `HOOK_END{verdict: abstain}`.
  - Un grupo de 8 clientes (`crush`, `vscode`, `cli`, `ci-bot`, `script-a`,
    `script-b`, `notebook`, `cron`) con ritmos distintos: unos frecuentes, otros
    que callan > 30 s (para ver apagado y expulsión), y momentos con > 5 activos
    (para ver el `+N`).
  - Cada cierto tiempo un motor "cae" unos segundos: todas sus respuestas en ese
    intervalo son `ok: false`.
- **Parte con hilo:** `fn spawn(rate, seed) -> Receiver<Event>` lanza un hilo
  que genera trazas al ritmo `rate` (peticiones/s, por defecto 2) y emite cada
  evento en su desfase real, intercalando trazas concurrentes. Al soltar el
  `Receiver`, el hilo termina.

## 5. Store (`store.rs`, puro)

- `fn ingest(&mut self, e: Event, now: Instant) -> bool` — guarda el evento en
  su traza, ordenado por `seq`; devuelve `false` si es duplicado
  (`trace_id`+`seq` ya visto). Solo los eventos nuevos pasan al reducer.
- Guarda **trazas completas**, máximo **500**; al superarlo descarta la más
  antigua. (Base para el replay y los filtros futuros, §10.)
- **Métricas:**
  - peticiones por segundo, ventana de **60 s** (un valor por segundo, para la sparkline);
  - recuento y % de `allow` / `deny` / `abstain` sobre `DECISION_MADE`; recuento de `ERROR`;
  - por motor: llamadas, fallos, última latencia, latencia media;
  - por cliente: última vez visto, peticiones;
  - suma de `LAGGED.dropped`; contador `descartados` (eventos que no deserializaron).
- Lista de decisiones recientes (para el feed): hora, veredicto, cliente, hook
  que decidió (`stops_at` o el último hook), confianza, `trace_id`.

## 6. Topología (`topology/`, puro)

### 6.1 Modelo

- Nodos:
  - `Client { name, state: Active | Idle }`
  - `Overflow { count }` — agrupa clientes que no caben
  - `Hub` — contenedor; hijos `Hook { name }` en el orden del pipeline
  - `Engine { name, state: Up | Down }` — `jev` y `laya`, siempre presentes
- Aristas:
  - cliente ↔ hub (una por cliente visible, y una para `Overflow`); los paquetes la recorren en ambos sentidos
  - hook → hook siguiente
  - hook ↔ motor: se **crea la primera vez** que llega un `ENGINE_REQUEST` con ese par; no hay mapa fijo
- `Packet { trace_id, from, to, started: Instant, ttl: Duration, status: Ok | Failed | Denied | Abstain }`.
  `progress(p, now) = clamp((now - started) / ttl, 0, 1)`; **no se almacena**.
- Constantes: `PACKET_TTL = 600 ms`, `CLIENT_IDLE = 10 s`, `CLIENT_GONE = 30 s`,
  `MAX_VISIBLE_CLIENTS = 5`.

### 6.2 Reducer

`fn reduce(&mut self, e: &Event, now: Instant) -> Vec<Cue>`

| Evento | Efecto en el modelo | `Cue` |
|---|---|---|
| `REQUEST_RECEIVED` | crea o reactiva el cliente; paquete cliente → hub | `ClientJoined{name}` si es nuevo |
| `HOOK_END` con `deny` | sin paquete (el veredicto vuelve con `DECISION_MADE`) | `Denied{hook}` |
| `HOOK_END` otro | paquete hook → hook siguiente (si lo hay) | — |
| `ENGINE_REQUEST` | crea la arista si no existe; paquete hook → motor | — |
| `ENGINE_RESPONSE` | paquete motor → hook (`Failed` si `ok=false`); motor `Down` si falla, `Up` si `ok` | `EngineDown{name}` al pasar de `Up` a `Down` |
| `DECISION_MADE` | paquete hub → cliente, con estado según el veredicto | — |
| `ERROR` | — | `Error{stage}` |
| resto | — | — |

`fn tick(&mut self, now: Instant) -> Vec<Cue>`: elimina paquetes con
`progress == 1`; pasa a `Idle` los clientes sin actividad en `CLIENT_IDLE`;
elimina los que superan `CLIENT_GONE` (`Cue::ClientLeft{name}`). Si hay más de
`MAX_VISIBLE_CLIENTS` activos, los visibles son los 5 con actividad más reciente
y el resto cuenta en `Overflow`; los paquetes de clientes no visibles salen o
llegan a `Overflow`.

**Determinismo:** la misma secuencia de `(evento, now)` produce el mismo modelo
y los mismos `Cue`. Es la base del replay futuro.

`fn has_live_packets(&self) -> bool` lo usa la app para decidir si pinta.

### 6.3 Layout

`fn layout(model, width, height) -> Vec<(NodeId, x, y)>` con **posiciones
fijas** (no Sugiyama), para que el grafo no se recoloque al entrar un cliente:
clientes en columna a la izquierda; hub en el centro con los hooks en fila;
motores debajo del hub, repartidos. Todas las posiciones caen dentro de
`width × height`.

## 7. Interfaz

### 7.1 App (estilo Elm)

- `enum Msg { Key(KeyEvent), Mouse(MouseEvent), Resize(u16, u16), Tick(Instant), Event(Event) }`.
- Bucle: `crossterm::event::poll(16 ms)` → leer todos los eventos de terminal
  pendientes → vaciar el `Receiver<Event>` → `update` → **pintar solo si**
  cambió el estado, hay paquetes vivos, hay un efecto en curso o `fx = full`.
  En reposo con `fx = off | events`: cero frames.
- **Pantallas en pila:** raíz = dashboard; `Nav::Push(Box<dyn Screen>)` /
  `Nav::Pop`. `esc` en la raíz no hace nada.
- `trait Screen { fn update(&mut self, ctx: &mut Ctx, msg: &Msg) -> Option<Nav>; fn draw(&self, ctx: &Ctx, f: &mut Frame, area: Rect); fn keys(&self) -> &'static [KeyHint]; }`.
  `Ctx` da acceso al store, al modelo de topología, al `FxMode` y al `now`.
- La ayuda (`?`) es un overlay generado con las teclas globales + `keys()` de la
  pantalla activa.

### 7.2 Teclas

| Ámbito | Teclas |
|---|---|
| Global | `q` salir · `?` ayuda · `f` ciclar fx `off→events→full` · `p` pausar (los eventos se encolan y se aplican al reanudar) · `esc` atrás |
| Dashboard | `tab` alterna foco **topología ↔ feed** |
| Topología con foco | flechas / `hjkl` pan · `+` / `-` zoom · `0` ajustar a la vista · `n` / `N` nodo siguiente / anterior · ratón: arrastrar = pan, rueda = zoom, clic = seleccionar |
| Feed con foco | `↑` / `↓` mover · `enter` abrir traza |
| Traza | `↑` / `↓` scroll · `esc` volver |

### 7.3 Dashboard

De arriba abajo:
1. **Cabecera:** `jevalon · fake · <req/s> req/s · fx:<modo>` (+ `descartados: N` si N > 0, + `fuente: cerrada` si el canal se cerró, + `PAUSA` si está pausado).
2. **Topología:** ocupa todo el espacio libre.
3. **Barra de métricas:** sparkline req/s (60 s), % allow/deny/abstain, errores,
   latencia de jev/laya. Con un nodo seleccionado, muestra sus datos en su lugar
   (cliente: peticiones y última vez; hook: recuentos por veredicto; motor:
   llamadas, fallos, latencia media).
4. **Feed:** decisiones recientes (hora, veredicto, cliente, hook, confianza).
5. **Pie:** atajos de la pantalla.

Tamaño mínimo **80×24**; por debajo, solo el texto "terminal demasiado pequeño".

### 7.4 Pantalla de traza (versión mínima)

Cabecera con `trace_id`, cliente y veredicto final. Debajo, línea de tiempo:
`seq`, `+ms` desde el primer evento, tipo, hook y detalle (score; motor ok/fallo
+ duración; veredicto). Colores por veredicto/estado. Solo lectura.

### 7.5 Widget de topología

Interfaz única, sea cual sea la implementación:

```
render(model: &Topology, layout, now: Instant, fx: &FxState, area: Rect, buf: &mut Buffer)
handle_input(msg: &Msg) -> Option<Selection>   // pan, zoom, ajustar, seleccionar
```

- Cliente `Idle` en gris; `Overflow` como `+N`; hub como contenedor con los
  hooks dentro; motor `Down` en rojo.
- Paquete = `●` interpolado sobre la arista según `progress`, coloreado por
  `status` (colores de `theme.rs`).

**Punto de decisión (primera tarea del plan): prueba de `rataflow`.** Criterios:
1. contenedor padre/hijo (hub con hooks);
2. un `EdgeContent` propio puede pintar `●` en un `progress` dado;
3. añadir y quitar nodos en caliente;
4. pan, zoom, ajustar y selección por teclado y ratón;
5. dibujar en un sub‑`Rect` junto a otros widgets;
6. funciona con `TestBackend` para snapshots.

Si fallan **1, 2 o 3** → **plan B**: `ratatui::widgets::canvas::Canvas`
(líneas braille + cajas) con pan/zoom propios (desplazamiento + escala) y
selección con `n`/`N`. Si fallan solo 4–6, se usa rataflow y se suple lo que
falte. La decisión y su motivo se anotan en este documento (§11).

### 7.6 Efectos (`fx.rs`)

- `enum FxMode { Off, Events, Full }`, por defecto `Events`; `--fx` /
  `JEVALON_FX`; `f` cicla en caliente.
- Los `Cue` del reducer se traducen a efectos tachyonfx; la topología no conoce
  tachyonfx.

| Disparador | `events` | `full` (además) |
|---|---|---|
| `Denied{hook}` | destello rojo en el hook | — |
| `ClientJoined` / `ClientLeft` | fade‑in / fade‑out del nodo | — |
| `EngineDown` | parpadeo y queda en rojo | — |
| arranque | transición de entrada del dashboard | — |
| siempre | — | fondo ambiental sutil, estela en paquetes, transición al cambiar de pantalla |

Con `off`, ningún efecto (solo paquetes). Con efectos activos, ~30 fps.

### 7.7 Tema (`theme.rs`)

Única fuente de colores y estilos: `allow` verde, `deny` rojo, `abstain`
amarillo, fallo rojo, `Idle` gris, motor `Up` neutro, acento para el foco y la
selección. Ningún otro módulo define colores.

## 8. Manejo de errores

- Pánico o error: siempre se restaura el terminal (hook de pánico + guard que sale del alternate screen y del raw mode).
- Evento que no deserializa: se descarta, `descartados += 1`, se sigue.
- Canal cerrado: la cabecera muestra `fuente: cerrada`; la TUI sigue viva.
- `seq` desordenado o duplicado: el store ordena e ignora duplicados.

## 9. Testing

| Qué | Cómo |
|---|---|
| `jevalon-events` | cada fixture de `schema/fixtures/` deserializa y re‑serializa equivalente |
| `fake::trace` | misma semilla → misma traza; trazas bien formadas (empieza en `REQUEST_RECEIVED`, acaba en `DECISION_MADE`, `seq` estrictamente creciente, `deny` corta los hooks siguientes, `ok=false` → `ERROR` + `abstain`) |
| `store` | ingesta, orden, duplicados, ventana de 60 s, %, por motor, por cliente, tope de 500 trazas |
| `topology` | cada fila de la tabla de §6.2 (modelo + `Cue`), caducidad de paquetes, `Idle`/expulsión, tope de 5 + `Overflow`, determinismo, `layout` dentro del área |
| widgets y pantallas | snapshots `insta` con `TestBackend` y `now` fijo |
| app | secuencias de `Msg` → estado: pila (`enter`/`esc`), foco (`tab`), `f`, `p`, `?` |
| todo | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` en verde al final de cada tarea |

## 10. Siguiente (fuera de este sub‑proyecto; no olvidar)

- **Trazas completas:** filtros por `trace_id` / hook / tipo, búsqueda y
  **replay animado de una traza en la topología** (reinyectar sus eventos con
  otro reloj; posible gracias a §5 y al determinismo de §6.2).
- **Núcleo:** config yaml + `.env`, EventBus, pipeline y hooks, cliente de
  motores con escalada, `mock`, `simulate`.
- **Daemon en red + CLI:** `serve`, WS `/events`, token, `run`, `tui` que conecta
  a un daemon o lo embebe; hub en rojo con daemon caído.
- Retirada del código Go.
- **Parado:** GUI web, SDK TS. Descartado por ahora: arrastrar nodos, minimapa,
  persistencia.

## 11. Decisiones registradas

- Rust para todo jevalon; Go solo como referencia.
- Arquitectura estilo Elm con pantallas en pila; bucle síncrono, sin tokio en la TUI.
- Clientes: nodo por cliente, tope de 5 visibles + `Overflow`, `Idle` a 10 s, fuera a 30 s.
- Hooks como subnodos del hub.
- Efectos configurables `off | events | full`, por defecto `events`.
- Interacción: pan, zoom, ajustar y seleccionar; sin arrastrar nodos.
- Resultado de la prueba de rataflow (0.1.0, con ejemplo compilado y test sobre `TestBackend` 110×40; no se pudo ejecutar el ejemplo interactivo por falta de TTY):
  1. Contenedor padre/hijo: **sí**. `Node::with_parent("hub")` coloca `is-malicious`, `jev-skill-router` y `jev-belay` dentro del recuadro del hub con posición relativa.
  2. `EdgeContent` propio con paquete: **sí**. `PacketEdge::render` llama a `ctx.render_path`, interpola con `point_along` sobre `ctx.path.points`, convierte con `ctx.world_to_terminal` y pinta `●` si `ctx.is_in_bounds`; el test lo encuentra a mitad de arista.
  3. Añadir y quitar en caliente: **sí**. `add_node`, `add_edge` y `remove_node` (que arrastra sus aristas) funcionan entre renders; el test ve `client-3` aparecer y desaparecer.
  4. Pan, zoom, ajustar y selección: **sí**, juzgado por API y test, no a mano. `pan`, `zoom_in`, `zoom_out`, `request_fit_view`, `select_next_node` y `selected_nodes` existen y se ejercitan en el test; el ratón llega por `handle_mouse_event` (no probado).
  5. Sub-`Rect`: **sí**. `f.render_widget(&mut flow, rect)` pinta solo dentro del `Rect` (`impl Widget for &mut Flow`).
  6. `TestBackend`: **sí**. Se lee el buffer y contiene `●`, `is-malicious` y `laya`. Cabe señalar que el ajuste de vista es diferido: conviene dibujar dos veces antes de comparar, y con áreas pequeñas el zoom recorta las etiquetas.
  - **Decisión: rataflow** (pasan 1, 2 y 3). La Tarea 9 usa `Flow<N, E>` con un `EdgeContent` propio y `widgets::geometry::point_along`.

## 12. Reparto por modelo

- **Haiku 4.5** (puro, acotado, con test exacto): `jevalon-events` + fixtures,
  `fake::trace`, `store`, `topology` (modelo, reducer, layout).
- **Sonnet 5.5** (integración y criterio visual): prueba de rataflow / plan B,
  widget de topología, `app` y `screen`, dashboard, traza, `fx`, `theme`, hilo de
  `fake::spawn`, binario.
