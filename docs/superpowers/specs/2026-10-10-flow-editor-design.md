# Editor visual de flujos — banco de trabajo (fase B, primera entrega)

**Estado:** spec escrita, pendiente de revisión.
**Fecha:** 2026-10-10.
**Ámbito:** `src/crates/jevalan-tui` (widgets reutilizados), un crate nuevo `src/crates/jevalan-edit`, `src/crates/jevalan-daemon` (dos rutas nuevas), `src/crates/jevalan` (subcomando).

## 1. De dónde viene

El roadmap acordado el 2026-10-08 tiene tres fases: **A — Decision Hub** (hecha), **C — Laboratorio** (hecha) y **B — editor visual** de composición de capacidades. Esta spec es la primera de las tres entregas de B; las otras dos (composición con `call`/`ensemble`/árbitro, y la medida del nodo que se edita) tendrán spec propia.

El objetivo de la fase B, en palabras del roadmap: componer capacidades —nodos Jev, llamada a un especialista, árbitro o ensemble— con una diferencia deliberada frente al editor de Jev Flow: **el nuestro se distingue por el hub, la telemetría en vivo y la TUI**, no por parecerse al suyo.

## 2. Decisiones ya tomadas

| # | Decisión | Por qué |
|---|---|---|
| D1 | **El YAML es el documento.** El editor abre `config/flows/*.yaml` tal cual y, al guardar, reescribe **solo** lo que se ha tocado: comentarios, orden y calibraciones sobreviven | Los flujos están llenos de notas de calibración escritas a mano (`config/flows/tool-risk-local.yaml` explica sus umbrales y su nodo `batch`); un volcado del parser las borraría |
| D2 | **El borrador se mide sin publicarse.** El editor envía su versión en curso al daemon, que la valida y la ejecuta sin meterla en su registro de flujos | El flujo `tool-risk-local` **sirve decisiones reales** al hook de Claude Code y al plugin de DSH. Un editor que para medir escriba en `config/flows/` convierte cada pulsación en un riesgo para ese servicio |
| D3 | **Subcomando propio**, no una pantalla más de `jevalan tui` | Un editor necesita su bucle de teclado y su espacio; la TUI del dashboard ya tiene cinco pantallas y una responsabilidad distinta (mirar, no tocar) |
| D4 | **Teclado primero**, sin ratón | Es lo que ya hace la TUI, y el ratón dobla el trabajo de la primera entrega sin cambiar lo que se puede hacer |
| D5 | **Guardado manual**, con aviso si el fichero cambió por debajo | El editor y la mano del usuario escriben el mismo fichero. Guardar automáticamente al validar publicaría en caliente un flujo a medio pensar, y con él lo que el plugin de DSH consulta en cada herramienta |
| D6 | **Validación continua con el parser real**, no con una copia de sus reglas | `jevalan_flow::parse` ya es la autoridad; duplicar sus comprobaciones en el editor garantiza divergencias |
| D7 | **La medida va en la tercera entrega**, no aquí | Medir el nodo editado exige los nodos de composición y un banco de aserciones por rango (los fixtures importados son de igualdad exacta y solo valen en `offline`; véase `docs/local-development.md`) |

## 3. Alcance

### Dentro

- Abrir un flujo de `config/flows/` (o el que se indique) y **navegar su grafo**.
- **Inspeccionar** un nodo: tipo, `instructions`, `criteria`, `when`, `out`, umbrales, y sus preguntas si es un `batch`.
- **Editar** los campos de un nodo y sus puertos de salida.
- **Añadir y borrar nodos** de los tipos que el motor ya soporta (`rule`, `noul`, `choice`, `score`, `batch`) y **recablear** puertos.
- **Validar en vivo** contra `jevalan_flow::parse`; mientras haya un error, el guardado está deshabilitado y el nodo culpable se señala.
- **Guardar** por parches sobre el texto original, con copia `.bak` y detección de cambios ajenos.
- Ver la **telemetría en vivo** del daemon mientras se edita (qué está decidiendo el flujo publicado).

### Fuera (con su entrega)

- Nodos nuevos (`call`, `ensemble`, árbitro): segunda entrega, y tocan el motor antes que la UI.
- Medir el nodo editado contra el banco: tercera entrega.
- Editor visual en web: el roadmap lo deja para después de la TUI.
- Ratón, deshacer/rehacer multi-nivel, y edición de `config/capabilities/*.yaml`: no en la primera entrega. El deshacer se limita al campo en edición.

## 4. Arquitectura

```
   jevalan edit config/flows/tool-risk-local.yaml
        │
        │  lee el texto tal cual ──────────────► Documento (texto + posiciones)
        │                                            │
        │                                            ├─► Grafo: nodos y aristas (para pintar)
        │                                            └─► Borrador: FlowDef en curso
        ▼
  ┌───────────────────────────────┐   POST /v1/flows/validate    ┌──────────────────────┐
  │  jevalan-edit (crate nuevo)   │ ───────────────────────────► │  daemon (ya existe)  │
  │  app · pantalla · documento   │   POST /v1/flows/draft/run   │  jevalan_flow::parse │
  │  reutiliza widgets de la TUI  │ ◄─────────────────────────── │  hub::execute        │
  └───────────────────────────────┘        errores, traza        │  bus de eventos      │
        ▲                                                        └──────────────────────┘
        │  WS /events (telemetría en vivo, ya existe)
        └───────────────────────────────────────────────────────────────
```

El daemon **no publica** el borrador: lo valida y lo ejecuta en el sitio, sin tocar su registro (`Registry`) ni emitir `FLOW_LOADED`. El flujo publicado sigue siendo el del fichero.

### Lo que se reutiliza y lo que no

El editor vive en un crate propio, pero **no arranca de cero**:

- **Se reutiliza tal cual**: `jevalan-flow` (parse, validación y `Run`), `jevalan-events` (los tipos de evento), y de la TUI los widgets de pintura `flow_graph` y `geometry`, más el patrón de bucle de terminal de `jevalan-tui::run` (que se copia, no se comparte: `run.rs` está atado al dashboard).
- **No se reutiliza la app del dashboard** (`app.rs`, `screen.rs`, store, cinco pantallas): el editor tiene otro modelo de foco, otro teclado y otra razón de ser. Compartirla obligaría a llenar la app de banderas de modo, que es la forma habitual de arruinar una pantalla que hoy funciona.
- **Dependencia nueva**: `jevalan-edit` dependerá de `jevalan-flow` y `jevalan-events`, y de la TUI solo si se decide compartir widgets en vez de copiarlos. Esa decisión es del plan, no de esta spec.

### Piezas

| Pieza | Dónde | Responsabilidad |
|---|---|---|
| `Documento` | `jevalan-edit` | El texto original, el `FlowDef` en curso y, por nodo, el tramo de texto que le corresponde. Única fuente de verdad de la edición |
| `Borrador` | `jevalan-edit` | Lo que se envía al daemon: el YAML serializado del `FlowDef`, con la misma forma que un fichero de `config/flows/` |
| Parcheador | `jevalan-edit` | Reescribe en el texto solo los nodos tocados, respetando comentarios, orden y comillas |
| Grafo | `jevalan-edit`, sobre la TUI | Modelo de nodos y aristas para pintar; reutiliza `widgets::flow_graph` y `widgets::geometry` |
| App y bucle | `jevalan-edit` | Teclado, foco, pantalla; reutiliza el patrón de `jevalan-tui::run` (terminal, pánico, tamaño mínimo) |
| Rutas de borrador | `jevalan-daemon` | `POST /v1/flows/validate` y `POST /v1/flows/draft/run` |

## 5. Las dos rutas nuevas

### `POST /v1/flows/validate`

Cuerpo: `{ yaml: "<texto del flujo>" }`. Respuesta: la misma forma que ya usa `GET /v1/flows` para un flujo inválido —`{ ok: bool, flow?: <definición>, error? }`—, con el error en el texto del `FlowError` real. **No publica nada y no toca el registro.**

### `POST /v1/flows/draft/run`

Cuerpo: `{ yaml, input, transport: "replay" | "live" | "record", cassette? }`. Ejecuta el flujo enviado una vez, con el mismo `Run`, el mismo `hub::execute` y los mismos eventos que un flujo publicado, y devuelve el `Ran` que hoy devuelve el camino interno: final, camino recorrido y confianza. **Los eventos del borrador van al bus con `trace_id` propio y sin `FLOW_LOADED`**, para que la TUI pueda pintarlos sin creer que el flujo ha cambiado; se distinguen por un campo `flow: "<nombre> (borrador)"`.

### Esquema de `config/flows/tool-risk-local.yaml` como cuerpo de prueba

No hay esquema nuevo que inventar: el cuerpo de `draft/run` es el mismo `input` que ya acepta `POST /v1/hub` para `tool.risk`.

## 6. El guardado

1. Se serializa el `FlowDef` en curso **y** se calculan los tramos de texto de los nodos modificados.
2. Se aplican los parches al texto original: sustitución del tramo de cada nodo tocado; los nodos nuevos se insertan tras el último nodo existente; los borrados eliminan su tramo completo, incluidos los comentarios que cuelgan de él.
3. Antes de escribir, se comprueba que el fichero **no haya cambiado** desde que se abrió (misma huella que al leer). Si cambió, no se escribe: se avisa y se ofrece recargar o guardar como `<nombre>.editado.yaml`.
4. Se escribe de forma atómica: temporal en el mismo directorio, y renombrado sobre el destino. **El repositorio no tiene hoy ningún utilitario de escritura atómica en Rust** (el `writeFileAtomic` del daemon es un módulo de Node del harness, ajeno a esto), así que el editor trae el suyo, sin dependencias nuevas: `std::fs::write` al temporal, `sync_all`, y `rename`. Y se deja `<fichero>.bak` con la versión anterior si no existía ya.
5. El guardado **no** avisa al daemon: el watcher de `config/flows/` ya recarga en caliente y publica la versión nueva, que es justo el comportamiento que se quiere.

El guardado está **deshabilitado** mientras la validación dé error. Un flujo inválido nunca llega al disco desde el editor.

## 7. La pantalla

```
┌─ flujo: tool-risk-local ──────────────── borrador: 3 cambios sin guardar ─┐
│                                                                            │
│   rm_root ──false──► pipe_sh ──false──► risks ──deny──► deny              │
│      │                    │                  ├──ask───► ask                │
│      └─true─► deny        └─true─► ask       └─else──► allow               │
│                                                                            │
├─ nodo: risks (batch) ──────────────────────────────────────────────────────┤
│  tipo      batch                                                           │
│  preguntas destructive · exfiltration · privilege · secret_exposure        │
│  route     2 reglas · else: allow · error: ask_error                        │
│                                                                            │
├────────────────────────────────────────────────────────────────────────────┤
│ válido · 6 nodos · borrador sin publicar · último evento: allow 274 ms      │
└────────────────────────────────────────────────────────────────────────────┘
```

- **Foco** con `tab` entre las tres zonas; dentro del grafo, las flechas mueven la selección por nodos y por aristas.
- **`e`** entra en el campo seleccionado del inspector; `esc` cancela la edición del campo; `enter` la confirma en el borrador (no en el disco).
- **`a`** añade un nodo del tipo elegido en un menú de una línea; **`d`** lo borra con confirmación; **`c`** recablea el puerto seleccionado.
- **`s`** guarda; **`r`** recarga desde el disco descartando el borrador, con confirmación; **`q`** sale avisando si hay cambios sin guardar.
- La banda inferior es la misma idea que el pie del dashboard: estado de validación, número de nodos, y el último evento del bus.

## 8. Errores y casos límite

| Caso | Comportamiento |
|---|---|
| El YAML no parsea al abrir | Se abre en modo **solo lectura**, con el error en la banda inferior; se puede ver pero no editar hasta que el fichero sea válido |
| Un nodo editado deja el flujo inválido | El nodo se marca, la banda inferior dice el error del parser y el guardado se deshabilita |
| El fichero cambió por debajo | Aviso al guardar, con la opción de recargar o guardar aparte (sección 6, paso 3) |
| El daemon no responde | El editor funciona: la validación cae al parser local (`jevalan_flow::parse`, ya es una dependencia) y solo se pierde la telemetría; se avisa en la banda inferior |
| Se borra un nodo al que apuntan puertos | El borrado se rechaza y se listan los puertos que lo referencian |
| El terminal se encoge | Aviso «terminal demasiado pequeño» y ninguna pintura hasta que vuelva, como la TUI |

## 9. Cómo se prueba

- **Unitario, sin terminal ni red**: el parcheador. Abrir un YAML con comentarios y calibraciones, cambiar un nodo, guardar, y comprobar que el texto resultante **conserva los comentarios** y que **vuelve a parsear** con `jevalan_flow::parse` dando el mismo `Flow` que el `FlowDef` en curso. Es la prueba que protege D1.
- **Unitario**: los casos límite de la sección 8 que no dependen del terminal (cambio por debajo, borrado con puertos huérfanos, YAML ilegible).
- **De integración, con el daemon**: las dos rutas nuevas contra un daemon de pruebas —validar un flujo bueno y uno roto, y ejecutar un borrador comprobando que **el registro del daemon no cambia** (`GET /v1/flows` sigue igual) y que el bus no emite `FLOW_LOADED`.
- **Manual, con guion escrito**: abrir `config/flows/tool-risk-local.yaml`, cambiar el umbral de `ask` en una regla `route` de 0.55 a 0.6, ver el error de validación si se escribe mal, corregirlo, guardar, y comprobar con `jevalan lab check` y `jevalan lab offline` que el banco sigue en verde.

## 10. Lo que esta entrega deja preparado

- La segunda entrega (composición) solo añade nodos al inspector y al motor; el banco de trabajo, el borrador y el guardado no cambian.
- La tercera (medida) usa `draft/run` con el banco de fixtures: por eso esa ruta nace ya con `transport`, aunque en esta entrega solo la use la prueba de integración.
