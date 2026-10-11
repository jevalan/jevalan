# Investigación: visualización de topología/grafo en la TUI

Fecha: 2026-05-11
Estado: investigación (previo a diseño)

## La pregunta

¿Existe ya una librería (preferiblemente del ecosistema Charmbracelet) para
dibujar un **grafo animado**: nodos tipo "chip" (el servidor `jev`/`laya`), nodos
cliente, conexiones entre ellos, y "paquetes" que viajan por las conexiones
—cliente → chip al consultar, chip → cliente al responder—?

## Conclusión

**No hay nada hecho que cubra el caso.** Nadie publica un widget de grafo
nodo/arista animado para terminal. Pero **sí existen las piezas base** sobre las
que construirlo sin reinventar el lienzo ni el motor de animación.

## Qué tiene Charmbracelet (y qué no)

| Repo | Qué es | ¿Sirve aquí? |
|---|---|---|
| `bubbletea` | Framework TUI (ya lo usamos, v1.3.10) | Sí: bucle de eventos/animación |
| `lipgloss` | Estilos (ya lo usamos) | Sí: colores/rutas de los nodos |
| `bubbles` | Componentes (table, help…) | No hay canvas ni grafo |
| `harmonica` | **Animación física de muelle** (no es gráficos) | Sí: interpolación suave de movimiento |
| `x/cellbuf` | Buffer de celdas de terminal (primitiva) | Sí, si no queremos dependencia externa |
| `mosaic` | Imagen → terminal | No (no es grafo) |
| `vhs`, `freeze` | Grabar/capturar terminal | No |

**No existe** widget de chart, grafo, diagrama ni canvas *oficial*. Lo confirma
el catálogo de `bubbles` (spinner, table, viewport, list, help…) y el propio
`harmonica`, que solo hace muelles, no representación de datos.

## Alternativas de terceros (la clave: compatibilidad con Bubble Tea v1)

| Librería | Lienzo de celdas real | ¿Bubble Tea v1? | Nota |
|---|---|---|---|
| **`github.com/NimbleMarkets/ntcharts`** (v0.5.1) | **Sí**: `canvas.New`, `SetCell`, `SetRune`, `SetString`, `View` | **Sí** (requiere bubbletea ≥1.2.2; tenemos 1.3.10) | La opción viable |
| `github.com/NimbleMarkets/ntcharts/v2` | Sí | **No** — exige Bubble Tea v2 (`charm.land/bubbletea/v2`) | Descartada hoy |
| `guptarohit/asciigraph` | No (devuelve string) | N/A | Solo gráficas de línea |
| `mum4k/termdash` | Braille (drawille), limitado | No (event loop propio) | Fuera de bubbletea |
| `gizak/termui` | Braille (drawille), limitado | No (termbox) | Fuera de bubbletea |

`ntcharts` aporta además gráficas (linechart, sparkline, barchart, heatmap), pero
lo que nos interesa es su **`canvas`**: una rejilla de celdas direccionable con
estilo por celda, que es exactamente la superficie para dibujar chips, aristas y
paquetes.

`termdash`/`termui` tienen un canvas **basado en braille** (sub-pixel) pero traen
su propio bucle de eventos, así que no encajan con nuestra arquitectura
`bubbletea`.

## Piezas elegidas (recomendación)

1. **Superficie de dibujo:** `ntcharts/canvas` v0.5.1 (Bubble Tea v1). Evita que
   escribamos un buffer de celdas a mano.
2. **Animación:** bucle de frames con `tea.Tick` (p. ej. 20-30 fps) y, si hace
   falta suavizar, `harmonica` para el muelle del "paquete". Para algo tan simple
   como un punto que avanza a lo largo de una arista, `tea.Tick` basta.
3. **Geometría:** un widget propio `tui/widget/topology` que, dado un modelo de
   grafo (nodos con posición + aristas), dibuje en el canvas: cajas de chip,
   líneas de arista (Bresenham sobre celdas) y paquetes animados.

**Nada de esto reinventa la rueda**: el lienzo es de `ntcharts`, la animación es
el bucle estándar de `bubbletea`, y solo escribimos la capa de dominio (nodos,
aristas, paquetes), que es específica de jevalan.

## El hueco real: hacen falta eventos de motor

La animación debe ser **fiel a la telemetría**, no decorativa. Hoy el bus emite
`REQUEST_RECEIVED`, `HOOK_START`, `ROUTED`, `CONFIDENCE_SCORE`, `HOOK_END`,
`DECISION_MADE`, `ERROR`, `LAGGED`. **No hay evento de llamada al motor**
`jev`/`laya` (la escalada ocurre dentro de `hooks.escalate`).

Para dibujar "cliente → chip al consultar" y "chip → cliente al responder"
faltan dos eventos: p. ej. `ENGINE_REQUEST` y `ENGINE_RESPONSE`, emitidos en la
ruta de escalada (donde ya se llama a `engine.Client`). Esto es un cambio de
**core** (`hooks`/`engine` + tipos de evento), no de la TUI.

## Cómo encaja con lo que ya existe

- **Core:** nuevos tipos de evento `ENGINE_REQUEST`/`ENGINE_RESPONSE`; el
  `store` ya los contará igual que el resto.
- **TUI:** una pantalla nueva `screens/topology` (registrar en `app`, sin tocar
  las demás) y un widget `widget/topology` reutilizable.
- **Tema:** los colores salen de `theme`, así que el grafo hereda la paleta.

Añadir la pantalla es exactamente el caso de uso para el que se hizo la
arquitectura por pantallas: crear carpeta + registrar.

## Riesgos / notas

- `ntcharts` v0.5.1 arrastra `bubbles v0.20.0` y `lipgloss v1.0.0` en su
  `go.mod`; nuestro `go.mod` ya usa esas familias. Hay que verificar que
  `go mod tidy` no degrade versiones.
- El canvas se repinta por frame; con anchos grandes y 30 fps conviene limitar
  el área de dibujo y no redibujar toda la pantalla.
- El movimiento es **cosmético** salvo que se dirija desde eventos reales; hay
  que evitar animar sin telemetría detrás (mentiría al usuario).

## Próximos pasos propuestos

1. Decidir alcance: ¿solo pantalla nueva de topología, o también los eventos
   `ENGINE_*` en core? (lo segundo es necesario para que el movimiento sea real).
2. Diseñar la pantalla: layout, nodos, aristas, política de animación (duración,
   fps, qué evento dispara qué paquete).
3. Implementar por tareas (core primero: eventos; luego widget; luego pantalla).
