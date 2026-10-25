# Jev — Rutas de backend con fallback — Diseño

Fecha: 2026-10-11
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-10-07-system-one-core-design.md` (flujos y backends),
`2026-10-08-decision-hub-design.md` (hub; capacidad `tool.risk` en local)

## 1. Contexto y propósito

Hoy el backend de un flujo es fijo: `defaults.backend` o el `backend` del nodo,
validado contra la lista de backends del daemon (`validate.rs`,
`FlowError::UnknownBackend`). El conductor `run_flow` monta el cuerpo —con el
`model` dentro— y llama a ese backend; si no responde por transporte (conexión
rechazada, timeout, DNS), el nodo cae a su puerto `error` y `tool-risk-local`
termina en `ask_error` (`fail-mode`, «el modelo local no respondió»). Un backend
caído degrada toda decisión, y en esta máquina Kev (`:8009`) y Laya (`:8021`) se
apagan a menudo.

Propósito: que un flujo declare una **ruta** —una lista ordenada de
`(backend, modelo)`— y el daemon use el primer miembro disponible, sin adivinar
puertos ni exigir contratos de salud.

## 2. Principios

- La disponibilidad se resuelve **al llamar**, no por sondeo previo.
- Solo el **fallo de transporte** dispara el salto; una respuesta —buena o
  mala— no lo dispara. Un 5xx/429 o una respuesta inservible siguen el camino
  actual.
- La **nube nunca entra sola**: apagada por defecto, opt-in por ruta.
- Puertos **fijos y declarados**, solo loopback; la disponibilidad la resuelve
  la ruta, no un escaneo.
- La traza sigue honesta: un nodo, un paso; se ve quién respondió.

## 3. Configuración

### 3.1 Backends

`Backend` gana `cloud: bool` (por defecto `false`). Un backend `cloud: true` es
el único que puede saltarse la puerta de la nube.

```yaml
backends:
  kev:  { url: "http://127.0.0.1:8009", timeout_ms: 5000 }
  laya: { url: "http://127.0.0.1:8021", timeout_ms: 5000 }
  openrouter: { url: "https://openrouter.ai", path: "/api/alpha/decisions", api_key_env: OPENROUTER_API_KEY, cloud: true }
```

### 3.2 Rutas

```yaml
routes:
  local:                      # forma corta: allow_cloud = false
    - { backend: kev,  model: kev-latest }
    - { backend: laya, model: laya-rl-agent }
  local-cloud:                # forma larga: hace falta para allow_cloud
    allow_cloud: true
    members:
      - { backend: kev,        model: kev-latest }
      - { backend: openrouter, model: jev-latest }
```

- El nombre de una ruta cumple `[a-z0-9-]+`, es distinto de `v1` y **no
  colisiona** con ningún backend.
- Cada miembro nombra un backend existente; el `model` es obligatorio en cada
  miembro.
- `allow_cloud` (por defecto `false`): con él apagado, los miembros cuyo backend
  sea `cloud` se **omiten** de la ruta. Una ruta con todos sus miembros cloud y
  sin `allow_cloud` es un error de configuración.
- La forma corta es una lista de miembros; la larga, un objeto con
  `allow_cloud` y `members` (variant `untagged`).

### 3.3 Dónde puede aparecer una ruta

- `defaults.backend` o el `backend` de un nodo: puede nombrar un backend **o una
  ruta**.
- `default_backend` del daemon: igual.

## 4. Validación de flujos

`jevalan_flow::parse`/`validate` recibe ahora, además de los nombres de backend,
los **nombres de ruta** (el daemon pasa backends ∪ rutas; también al editor,
`flows.rs` y `draft.rs`):

- Un `backend` que no esté en backends ∪ rutas sigue siendo `UnknownBackend`.
- Si el `backend` nombra una **ruta**, el `model` del nodo/`defaults` es
  **opcional y se ignora** (manda el del miembro). Si además viene declarado, el
  daemon lo **avisa** al cargar el flujo: nunca en silencio.
- Si nombra un **backend**, el `model` sigue siendo obligatorio (`MissingModel`
  como hoy).
- `default_backend` del daemon debe estar en backends ∪ rutas.

## 5. Ejecución (run_flow)

`Next::Ask { backend, model, … }` y `Next::BatchAsk` conservan el **nombre**
declarado. El conductor lo resuelve:

1. **Backend**: un miembro `(backend, model del flujo)`.
2. **Ruta**: sus `members` en orden, ya filtrados por `allow_cloud`.

Por cada miembro, el conductor **reconstruye el cuerpo con el modelo del
miembro** (`request_body(model, …)`) y llama a `Io::backend`/`backend_many`:

- `Ok` → el nodo se cierra con ese miembro (`PathStep.backend` = miembro).
- `Err` (transporte) y quedan miembros → siguiente. Se emite un
  `BACKEND_REQUEST` por intento.
- `Err` y no quedan miembros → el nodo toma su puerto `error` como hoy.

El plazo efectivo del que llama sigue mandando: la capacidad del hub impone
`deadline_ms` y `/v1/decide` hoy no impone ninguno. Si el miembro siguiente no
cabe en el tiempo restante, no se intenta.

## 6. Traza y eventos

- `PathStep` gana `tried: Vec<String>` —los backends intentados antes del que
  respondió—; `backend` sigue siendo el que respondió. Se serializa solo si no
  está vacío (`skip_serializing_if`), para no ensuciar el esquema. La invariante
  D2 («un nodo, un paso») queda intacta.
- `NODE_START` conserva el nombre declarado por el flujo (ruta o backend).
- `BACKEND_REQUEST` nombra el **miembro** de cada intento.
- `PATH`/TUI: mostrar `backend` y, si `tried` no está vacío, los intentos
  previos. Render en la TUI: fuera de alcance de v1.

## 7. Errores y límites

| Caso | Comportamiento |
|---|---|
| Fallo de transporte (`Err`) | Salta al siguiente miembro |
| HTTP 5xx / 429 | **No** salta: `judge` lo trata como hoy |
| Respuesta inservible (falta una pregunta, JSON inválido) | **No** salta: puerto `error` del nodo |
| Todos los miembros fallan | Puerto `error` del nodo, como hoy |
| Miembro `cloud` con `allow_cloud: false` | Se omite; nunca se llama |
| Transporte `Replay`/`Record` | **Sin** fallback (cassettes deterministas) |
| Passthrough `/{backend}/v1/systemone` | Fuera de alcance: sigue nombrando un backend concreto |

## 8. Configuración de ejemplo

`config.example.yaml` gana un bloque `routes` con un ejemplo local, y
`config/lab/config.local.yaml` declara `routes: { local: [kev, laya] }` para el hook.

## 9. Pruebas

- **Config**: colisión backend/ruta, miembro inexistente, `allow_cloud` con
  miembros cloud, ruta toda-cloud sin `allow_cloud`.
- **Validación de flujos**: `backend` de ruta sin `model` es válido; `backend`
  de ruta con `model` avisa; `backend` desconocido sigue fallando.
- **Conductor**: primer miembro cae por transporte → responde el segundo;
  `PathStep.backend` y `tried` correctos; **no** se prueba el cloud con
  `allow_cloud: false`; un 5xx **no** provoca salto; agotar la ruta cae al
  puerto `error`.
- **Integración**: daemon con un backend muerto (`:8009`) y otro vivo;
  `tool.risk` decide por el segundo.

## 10. Fuera de alcance (v1)

- Contratos de salud por backend (mecánica B).
- Rutas en el passthrough `/{backend}/…`.
- Presupuesto de plazo por miembro (hoy manda el plazo del hub).
- Render de `tried` en la TUI y nodos de ruta en la topología.
