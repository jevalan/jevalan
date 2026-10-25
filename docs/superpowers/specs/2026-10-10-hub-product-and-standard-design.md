# Jev Hub como producto y como estándar — perfil, manifiesto y conformidad

**Estado:** borrador de diseño, pendiente de validación antes de su plan.

**Meta declarada:** jevalan es (b) producto — otros hosts lo consumen — y (c) estándar — otros implementan el contrato. Este documento fija qué significa eso, qué falta y en qué orden, y decide explícitamente **b antes que c**.

## 1. De dónde viene

De [`2026-10-08-decision-hub-design.md`](./2026-10-08-decision-hub-design.md), que dejó el hub funcionando y anotó como fases no implementadas el *adaptador MCP* (fase 1) y el *descubrimiento dinámico* (fase 4). Este documento convierte esas dos fases en la meta y las sitúa.

Dos mediciones externas sostienen el diseño:

- **El contrato del clasificador ya es multi-implementación.** Un solo gateway (OpenRouter) sirve **19 modelos de decisión** de una docena de fabricantes, y hay al menos otro servidor que implementa `POST /v1/systemone` en local (Ollama). La parte "clasificador" no hay que estandarizarla: ya lo está.
- **Fuera hay mucho que decide y poco que se pueda invocar.** El mapa [`jevalan-hub-scout`](../../../../jev/jevalan-hub-scout) midió el ecosistema: 305 entradas `agents`, de las que ~174 tienen una decisión que servir, y solo una está adaptada de verdad (`tool.risk` con Toolgate).

## 2. Por qué (b) es el camino a (c)

Un estándar no se adopta por su especificación. Se adopta cuando **(1)** existe una implementación que los demás tienen que igualar y **(2)** cumplirlo es barato de **comprobar**. Las dos cosas se construyen desde el producto: el enchufe crea consumidores reales, y la suite de conformidad convierte el documento en algo verificable.

Corolario de orden: **el registro va el último**, y solo si antes alguien más ha cumplido. Publicar un índice de nada es la forma más rápida de que el formato muera sin que nadie lo note.

Y la regla que sostiene la confianza en los dos casos, y que ya está en el código:

> **El manifiesto declara necesidades; el consumidor pone el binding.**

El comando, la URL y las variables nunca viajan en el artefacto publicado. Es lo que permite decir "esto no ejecuta nada por ti" tanto en una demo de producto como en la revisión de seguridad de un tercero.

## 3. Lo que ya existe y no se reinventa

| Pieza | Dónde | Qué aporta aquí |
| --- | --- | --- |
| Envoltura `jev-hub/0.1` (`status` + `decision` opaca + `provider` + `trace`) | `src/crates/jevalan-hub/src/{envelope.rs,capability.rs}` | Es el contrato de cable que el perfil publica |
| Cara pública de una capacidad | `Capability::summary()` | Ya es, literalmente, la entrada de un registro: versión, descripción, proveedor (id y tipo), esquemas, plazo. Nunca comando, entorno ni URL |
| Descubrimiento de instancia | `GET /v1/hub/capabilities` | Base del `/.well-known` |
| Tres formas de proveedor | `Provider::{Flow, Exec, Http}` | Es el eje de "cómo se adapta cada proyecto" |
| Laboratorio | `src/crates/jevalan-lab`: fixtures, cassettes, `record`/`replay`, presupuesto, offline/live | **Es el embrión de la suite de conformidad** |
| SDK de cliente | `src/sdk-ts/` | Lo que usará el proveedor de referencia |
| Contrato base | System One `POST /v1/systemone` | El perfil se apoya en él, no compite con él |

## 4. Decisiones de diseño

### 4.1 El perfil es un perfil de System One, no un protocolo nuevo

Se publica **una página** que dice: el transporte hacia el host es MCP; el contrato del clasificador es System One; la envoltura de decisión es `jev-hub/0.1`; el tipado es JSON Schema por capacidad; la traza sigue las convenciones de GenAI de OpenTelemetry.

**Alternativa rechazada:** definir un protocolo propio de decisión. Sería el tercer formato, perdería la compatibilidad con los 19 modelos ya disponibles y obligaría a TypeSafe a elegir entre su contrato y el nuestro.

**Consecuencia aceptada:** el upstream natural es TypeSafe. Jevalan aporta la capa que falta *encima* del contrato base, no un formato rival.

### 4.2 El manifiesto sube a v2, y esto es un bump obligatorio

`CapabilityDef` usa `#[serde(deny_unknown_fields)]`, así que añadir campos no es opcional ni aditivo: o se declaran en v2, o el manifiesto se rechaza. Campos de v2:

```yaml
manifest_version: "2"
namespace: io.github.riskaversetech     # propiedad verificable del publicador
version: "1"                            # semver del CONTRATO de la capacidad
description: "Riesgo de una llamada a herramienta (Toolgate)"
publisher: { repo: "https://github.com/RiskAverseTech/toolgate", license: "Apache-2.0" }
requires:                               # necesidades, nunca bindings
  runtime: node
  env: [TYPESAFE_API_KEY, OPENROUTER_API_KEY]   # NOMBRES; jamás valores
  network: [api.typesafe.ai, openrouter.ai]
  platform: any                         # any | unix | windows
input_schema: { $file: "schemas/tool.risk.input.json" }
decision_schema: { $file: "schemas/tool.risk.decision.json" }
provider:                               # LOCAL: no se publica nunca
  id: toolgate
  exec: { command: ["node", "${TOOLGATE_CLI}", "decide"], env: [TYPESAFE_API_KEY] }
  abstain_when: "response.source == 'no-opinion'"
  error_when: "response.source == 'fail-mode'"
defaults: { deadline_ms: 5000 }
```

**El nombre de la capacidad sigue siendo el del fichero** (`tool.risk.yaml` → `tool.risk`), como hoy, así que no se repite en el manifiesto: el identificador global es `<namespace>/<nombre del fichero>`. Un campo que repita el nombre del fichero solo añade una forma de contradecirse.

Dos reglas que hacen falta para que el índice sea útil:

- **El `digest` no cubre el bloque `provider`, y se calcula sobre la capacidad ya resuelta** (con los esquemas dentro, no con la referencia `$file`). Sin lo primero, el binding alteraría el hash; sin lo segundo, dos capacidades que apuntan al mismo fichero con contenidos distintos compartirían digest, y quien fijara por hash estaría fijando una referencia y no un contrato.
- **`requires.env` es informativo, no una petición.** Quien consume decide qué inyecta; el hub no lee variables que el manifiesto no declare en su `exec.env`.

`namespace` es el campo que evita la suplantación: `tool.risk` es un nombre genérico y sin espacio de nombres cualquiera publica el suyo. La propiedad se verifica por el `publisher.repo` (mismo modelo que los registros de paquetes: el dueño del repo controla su namespace).

### 4.3 La abstención es el rasgo original, y se mantiene

Los precedentes de "API de decisión" que existen fuera (webhooks de admisión de Kubernetes, OPA, Cedar) modelan el "no puedo decidir" vía error o estado. MCP no tiene el concepto. Aquí es un **estado de primera clase** con tres consecuencias que la suite de conformidad debe verificar:

1. `abstain` y `error` **nunca** producen permiso ni ejecución.
2. `abstain` **no** equivale a `ok` con decisión vacía.
3. Un plazo agotado produce `error` con código estable, no una decisión por defecto.

### 4.4 El segundo consumidor es gratis: MCP hacia Crush

No se escribe un hub en otro lenguaje para "demostrar" el estándar. Se expone el hub por MCP (fase 1 ya documentada) y **Crush pasa a ser el segundo implementador del rol consumidor**: otro lenguaje, otro equipo, otra agenda. Verificado en esta sesión que Crush carga servidores MCP y que la frontera de nombres es `mcp_<servidor>_<tool>`.

Es la independencia más barata que se puede comprar, y además es la que revela los defectos de la envoltura antes de publicarla.

### 4.5 El proveedor de referencia en TypeScript, pero **no ahora**

**Fuera de alcance de esta entrega, con disparador explícito.** Se escribirá cuando pase una de dos cosas: (i) un tercero pregunte cómo implementarlo en su lenguaje, o (ii) el enchufe MCP demuestre que la envoltura no encaja fuera de jevalan.

Cuando llegue, el lenguaje es **TypeScript**, por dos razones medidas: jevalan ya trae `src/sdk-ts/` (el proveedor haría de paso de prueba del SDK), y 133 de las 305 entradas `agents` del ecosistema son TypeScript, o sea es el lenguaje que copiarían los terceros.

Escribirlo hoy sería construir un segundo implementador para un estándar que nadie ha pedido todavía.

## 5. La suite de conformidad

Es el entregable que convierte el perfil en estándar, y no es un documento: son **casos fijos con replay**.

- **Qué comprueba:** los criterios del contrato, ya fijados: resolver una capacidad sin invocar a las demás; dos decisiones con esquemas distintos bajo la misma envoltura; versión o esquema incompatibles → `error`; `abstain` y plazo agotado nunca dan `decision`; la respuesta conserva proveedor y duración y no ejecuta efectos; cambiar el proveedor de una capacidad por configuración sin tocar al consumidor; y que ni la envoltura ni los eventos lleven comando, entorno, URL, `input` ni `decision`.
- **Cómo se ejecuta:** offline determinista (fixtures y replay, idéntico en cada ejecución) y live con presupuesto declarado, distinguiendo *reproducir el procedimiento* de *garantizar la respuesta*.
- **Por qué es adoptable:** cualquiera puede correr los casos contra su implementación sin hablar con nosotros ni gastar un céntimo.
- **Lo que ya existe:** el laboratorio trae fixtures, cassettes, `record`/`replay` y tope de coste; y `jevalan-hub-scout` ya demostró el patrón (árboles congelados en `tests/fixtures/` + un test que los reproduce y falla si el resultado cambia).

## 6. El índice

- **Formato:** una lista de manifiestos *publicables* (los de §4.2 sin el bloque `provider`) con su `digest`, en un repositorio de datos con el patrón de `awesome-jev` (datos + artefacto generado).
- **Distribución del binding:** aparte y local, por decisión de §2.
- **Orden:** después de §5. Un índice sin suite de conformidad publica manifiestos que nadie puede verificar.

## 7. Criterios de aceptación

1. El perfil cabe en una página y nombra un estándar existente para cada capa (transporte, contraste del clasificador, envoltura, tipado, traza).
2. Un manifiesto v1 existente **falla** con v2 y el error dice qué campo falta (el bump no es silencioso).
3. El `digest` de un manifiesto es idéntico en dos máquinas distintas y no cambia al cambiar el bloque `provider`.
4. `GET /.well-known/jev-hub.json` devuelve lo mismo que `/v1/hub/capabilities`, y ninguno de los dos contiene comando, entorno ni URL.
5. La suite de conformidad corre offline y da el mismo resultado byte a byte en dos ejecuciones.
6. Un cliente MCP externo (Crush) resuelve al menos una capacidad de punta a punta sin saber que jevalan existe por dentro.
7. `requires.env` declarado y `exec.env` efectivo pueden diferir: el hub inyecta solo lo que el manifiesto pide en `exec.env`.

## 8. Fuera de alcance

- Registro remoto con `push`/`pull` y firma criptográfica. El índice es estático a propósito.
- Federación entre hubs y selección entre varios proveedores de una capacidad (fase 3 de la hoja de ruta; el descubrimiento dinámico es su prerequisito).
- El proveedor de referencia en TypeScript, hasta su disparador (§4.5).
- Editor visual: tiene su propia spec ([`2026-10-10-flow-editor-design.md`](./2026-10-10-flow-editor-design.md)).
- Cualquier promesa de efectos: el contrato solo cubre decisiones.

## 9. Fases

| Fase | Entrega | Medida de que está hecha |
| --- | --- | --- |
| 1 — Perfil y manifiesto v2 | página de perfil; `CapabilityDef` v2 con namespace, publisher, requires; digest canónico | Criterios 1, 2 y 3 |
| 2 — Enchufe MCP | hub expuesto por MCP; `/.well-known/jev-hub.json` | Criterios 4 y 6 |
| 3 — Suite de conformidad | casos fijos + replay, offline y live | Criterio 5 |
| 4 — Índice | manifiestos publicables con digests | Criterio 7 y adopción externa |
