# Arquitectura de la TUI de jevalan — Diseño

Fecha: 2026-05-11
Estado: aprobado en conversación, pendiente de revisión de spec
Spec previa: `docs/superpowers/specs/2026-05-10-jevalan-design.md` (Hito 1)

## 1. Propósito

La TUI actual es una única pantalla (`internal/tui/model.go`) que crecerá sin
control en cuanto se añadan pantallas y opciones. Este diseño la convierte en
una **arquitectura por pantallas** donde añadir una vista u opción es un cambio
local (crear `screens/<x>/` y registrarla), no una edición en un componente
central.

Objetivo: la TUI es la interfaz principal; debe admitir nuevas pantallas, un
keymap extensible y control del daemon, sin volverse caótica.

## 2. Principio rector: frontera core / TUI

Regla de dependencias, **unidireccional**:

```
cmd  ──▶  internal/tui  ──▶  internal/{store,daemon,events,pipeline,hooks,engine,config,server}
              (solo presentación)              (core: sin tea/lipgloss)
```

- **Core**: `store`, `daemon`, `events`, `pipeline`, `hooks`, `engine`,
  `config`, `server`. **Nunca** importan `tea` ni `lipgloss`.
- **TUI**: solo presentación. Puede importar core; core **nunca** importa TUI.
- **Regla dura:** si algo parece necesitar estar en dos sitios, está mal
  ubicado — se mueve a core y la TUI lo consume. Nada de lógica duplicada.

Consecuencia inmediata: la lógica de ciclo de vida del daemon
(`startServer`/`probeDaemon`/`resolveDaemon`), hoy mal ubicada en
`cmd/jevalan/serve.go`, se mueve a `internal/daemon`.

## 3. Estructura de paquetes

```
internal/
├─ store/                # CORE: estado compartido, sin UI
│  ├─ store.go           # ring buffer de eventos, traces, contadores, Snapshot
│  └─ store_test.go
├─ daemon/               # CORE: ciclo de vida del daemon
│  ├─ daemon.go          # Resolve (attach-o-arranca), Probe, Handle, Reload
│  └─ daemon_test.go
├─ events/  pipeline/  hooks/  engine/  config/  server/   # CORE existente
└─ tui/                  # SOLO presentación
   ├─ app/               # router, registro de pantallas, keymap global, statusbar
   │  ├─ app.go
   │  ├─ router.go
   │  ├─ keys.go
   │  └─ app_test.go
   ├─ screen/            # contrato Screen + Context (usa tea: es UI)
   │  └─ screen.go
   ├─ theme/             # paleta y estilos centralizados
   │  └─ theme.go
   ├─ widget/            # componentes reutilizables (mixto: Bubbles + propios)
   │  ├─ panel.go
   │  └─ panel_test.go
   └─ screens/
      └─ dashboard/      # único screen completo por ahora
         ├─ dashboard.go
         └─ dashboard_test.go
```

## 4. Contratos

### 4.1 Core: `internal/store`

```go
type Store struct{ /* ring buffer + índices */ }

func New(capacity int) *Store                 // capacity por defecto: 500
func (s *Store) Add(e events.Event)                   // ring buffer acotado
func (s *Store) Events() []events.Event               // copia ordenada
func (s *Store) Snapshot() Snapshot
func (s *Store) Clear()
func (s *Store) Subscribe() (<-chan struct{}, func()) // aviso "hay cambios", sin payload

type Snapshot struct {
	Total, Hooks, Decisions, Errors int
	Traces                          int
	Last                            *Decision // nil si aún no hay decisiones
}

type Decision struct {
	TraceID    string
	Verdict    string
	Route      string
	StopsAt    string
	Confidence float64
}
```

- `Subscribe` emite señales **coalescidas** ("hay cambios"); nunca envía datos.
- `Snapshot` es la **única** lectura agregada para las pantallas.

### 4.2 Core: `internal/daemon`

```go
type Handle interface {
	Addr() string
	Stop()
	Reload(cfg config.Config) error
}

// Resolve reutiliza un daemon que ya responde en cfg.Server.Addr; si no,
// arranca uno (con fallback a puerto efímero si la dirección está ocupada).
func Resolve(ctx context.Context, cfg config.Config, bus *events.Bus) (Handle, error)

// Probe indica si un daemon jevalan responde en addr.
func Probe(ctx context.Context, addr string) bool
```

- `Handle.Stop` sobre un daemon **reutilizado** es un no-op (no mata algo ajeno).
- La construcción del pipeline (hooks) y del servidor HTTP vive aquí.

### 4.3 UI: `internal/tui/screen`

```go
type Screen interface {
	ID() string
	Title() string
	Init(ctx Context) tea.Cmd
	Update(msg tea.Msg) (Screen, tea.Cmd) // Elm: devuelve la pantalla nueva
	View(width, height int) string
	Keys() []key.Binding                  // alimenta el help
}

type Context interface {
	Store() *store.Store
	Daemon() daemon.Handle
	Theme() theme.Theme
	GoTo(id string) tea.Cmd
}
```

### 4.4 UI: `internal/tui/app`

```go
func New(ctx screen.Context, screens ...screen.Screen) *App
func (a *App) Init() tea.Cmd
func (a *App) Update(msg tea.Msg) (tea.Model, tea.Cmd)
func (a *App) View() string
```

- `App` compone **cabecera** + pantalla activa + **statusbar/help**.
- El `App` no contiene lógica de negocio: solo navegación, keymap global y
  composición.

## 5. Flujo de datos y eventos

```
cmd
 └─ arma core: config → events.Bus → store.Store → daemon.Resolve(...) → server
     │
     ├─ goroutine WS:  /events  ──frame──▶ store.Add(e)
     │                                        └─ store.Subscribe() dispara "dirty"
     └─ tui.App.Run(program)
          p.Send(storeChangedMsg{})  ◀── única suscripción, en app
                     │
                     ▼
          App.Update ──▶ pantalla activa (Screen.Update) ──▶ lee store.Snapshot()
```

Mensajes de dominio, definidos **en `tui/app`**, no en core:

| tea.Msg | Origen | Efecto |
|---|---|---|
| `storeChangedMsg{}` | señal del store | pantalla activa re-renderiza leyendo `Snapshot()` |
| `daemonStatusMsg{Addr string; Up bool}` | sondeo `/healthz` cada 2 s | cabecera (proxy up/down) |
| `screenChangedMsg{}` | router | re-render tras navegar |
| `tea.WindowSizeMsg` | bubbletea | `app` cachea tamaño y lo pasa a `View(w,h)` |

Reglas:
- **Una sola** suscripción a `/events` en todo el proceso (la de `app`).
- La señal del store solo dice "hay cambios"; el dato se lee con `Snapshot()`.
- `App.Init` devuelve un `tea.Cmd` que espera una señal del store y produce
  `storeChangedMsg`, reemitiéndose (patrón estándar de bubbletea). No hay
  goroutines sueltas enviando mensajes.
- Las pantallas nunca tocan el bus ni el WS.
- Las acciones de daemon se ejecutan en un `tea.Cmd` y devuelven
  `daemonStatusMsg` (nada de estado optimista).

## 6. Keymap, navegación y help

**Global (`tui/app/keys.go`)**, siempre activo, gestionado por `app`:

| Tecla | Acción |
|---|---|
| `tab` / `shift+tab` | pantalla siguiente / anterior |
| `1..9` | ir directo a la pantalla N |
| `?` | mostrar/ocultar ayuda (`bubbles/help`) |
| `q` / `ctrl+c` | salir |
| `ctrl+r` | recargar config (acción de daemon) |

**Por pantalla**, declarado en `Screen.Keys()`, activo solo cuando está visible.
Dashboard: `c` limpiar, `b` abrir dashboard web, `s` arrancar proxy, `x` parar
proxy. La recarga de config es **solo** global (`ctrl+r`): no se declara `r` en
la pantalla para no duplicar la acción.

Reglas:
1. `app.Update` resuelve primero el keymap global; si no es global, delega a la
   pantalla activa.
2. El help se **genera** concatenando keymap global + `Screen.Keys()`; añadir una
   tecla es declararla en su `key.Binding`.
3. Footer corto siempre visible; `?` abre la ayuda completa.
4. **Una tecla, una acción, un dueño.** Global → `app`; específica → la pantalla.
   Nada de teclas duplicadas.
5. **Statusbar** compartida (parte de `app`): pantalla activa · proxy `up`/`down`
   · `addr` · nº eventos.

## 7. Testing

- **`store`**: capacidad del ring buffer, contadores por tipo, `Snapshot`
  (traces, última decisión incl. `nil`), `Subscribe` dispara "dirty" sin payload.
- **`daemon`**: `Probe` contra servicio vivo/muerto; `Resolve` reutiliza un
  daemon existente y arranca si no lo hay; `Stop` no mata uno reutilizado.
- **`app`/router**: orden del registro, `tab`/`shift+tab`/numéricas, precedencia
  global→pantalla, y que el help incluye el keymap global **más** el de la
  pantalla activa.
- **Pantallas**: se conducen con `tea.Msg` (`WindowSizeMsg`, `storeChangedMsg`,
  `KeyMsg`) y se afirma `View()` + el `tea.Cmd` devuelto. Para el layout,
  render-a-string e inspección.
- Sin mocks de `tea`: se prueba el `Update`/`View` reales.
- Comandos: `go test ./...`; `cd sdk-ts && npm test`.

## 8. Migración incremental (cada paso deja la suite verde)

1. **Core primero**: crear `internal/store` e `internal/daemon` (mover
   `startServer`/`probeDaemon`/`resolveDaemon` fuera de `cmd`), con tests; `cmd`
   pasa a usarlos.
2. Crear `tui/theme`, `tui/screen`, `tui/app` + router con **una** pantalla
   registrada: `screens/dashboard`, que envuelve el dashboard actual
   implementando `Screen`.
3. Migrar los tests del viejo `tui.Model` a la pantalla; borrar
   `internal/tui/model.go` cuando ya no lo use nadie.
4. Cablear `cmd`: core → `daemon.Resolve` → `tui.App` → `tea.NewProgram`; el
   `View` recibe tamaño por `WindowSizeMsg`.
5. Statusbar + help (`?`) y acciones de daemon (`s`/`x` en la pantalla,
   `ctrl+r` global).
6. Sólo entonces, pantallas nuevas (Decisiones, Hooks, Ajustes) son
   "crear carpeta + registrar".

Regla: un paso = un commit verde; nada de deuda arrastrada entre pasos.

## 9. Fuera de alcance

- Pantallas de Decisiones/Hooks/Ajustes (sólo se deja el andamiaje).
- Persistencia del historial en disco.
- Mouse / ratón.
- Command palette / búsqueda global.
- Tema configurable por el usuario (la paleta queda fija en `theme`).

## 10. Criterios de éxito

- Añadir una pantalla nueva no requiere tocar ninguna pantalla existente.
- El help se genera desde los keymaps, sin listas manuales.
- `internal/tui` no contiene estado de negocio duplicado; todo dato compartido
  vive en `internal/store`.
- La suite (Go + TS) sigue verde y sin regresiones en la TUI actual.
