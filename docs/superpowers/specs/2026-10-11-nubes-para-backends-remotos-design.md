# Nubes para los backends remotos — Diseño

Fecha: 2026-10-11
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-10-07-rust-tui-dashboard-design.md`, `2026-10-08-decision-hub-design.md`, `2026-10-11-pantalla-de-configuracion-design.md`
Referencia: [`docs/local-models.md`](../../local-models.md) — qué modelos locales hay y cómo se levantan

## 1. Contexto y propósito

La topología dibuja todo backend como un chip DIP con patillas
([`widgets/topology.rs:124`](../../../src/crates/jevalan-tui/src/widgets/topology.rs#L124)). El chip nació para
los motores simulados del esqueleto, donde todos vivían en la misma máquina. Ya no es el caso: la config
del daemon mezcla procesos locales con servicios de fuera —`config/lab/config.yaml` declara
`ollama` en `http://localhost:11434`, y `typesafe`/`openrouter` en `https://api.typesafe.ai` y
`https://openrouter.ai`— y la topología los pinta igual. Mirándola no se sabe si una llamada se queda
en la máquina o sale a internet, que es justo lo que a este proyecto le importa
([`docs/local-models.md`](../../local-models.md) existe para poder probarlo todo «sin que salga nada hacia
la nube»).

Propósito: que la forma del nodo diga **dónde vive** el backend. El chip con patillas se queda para lo que
está en la placa; lo que está fuera se dibuja dentro de una nube.

Éxito =

1. Un backend cuyo host no es de esta máquina se dibuja como nube; uno local sigue con patillas.
2. La nube lleva el mismo nombre y el mismo `● up`/`✖ down` que el chip, y ocupa el mismo hueco: el layout
   no cambia y ningún test de «nada se dibuja fuera del área» se rompe.
3. El evento `BACKENDS` sigue sin llevar urls, ni hosts, ni claves: solo el hecho de estar fuera.
4. Con `--fake` se ven las dos formas a la vez. Con un daemon sin backends remotos, el JSON del evento es
   **byte a byte** el de hoy.

## 2. Fuera de alcance

- **Override manual**: no habrá `remote: true` en la config para marcar a mano. Si algún día hace falta
  (un backend en la LAN que se quiera ver como local), se añade entonces: es aditivo.
- **El switch, los puertos, el hub, el feed y las métricas**: quedan como están.
- **La pantalla de configuración y el registro `servers.yaml`**: tienen su propio spec.
  El registro no se usa aquí a propósito: dice «no lo arranco yo», no «está fuera».
- **Enseñar la url o el host** en la TUI: ni en la nube, ni en las métricas, ni en el detalle del nodo.
- **Que la demo tenga nubes**: sus mocks son loopback y el daemon los clasificará locales (ver §7).
- **Animar la recolocación de los nodos**: que un nodo se deslice hasta su sitio nuevo cuando el layout
  cambia es un cambio del layout, no del icono. Queda apuntado en §9, con por qué hay que hacerlo a mano.

## 3. La regla: local o remoto

`Backend::is_remote(&self) -> bool` en [`config.rs`](../../../src/crates/jevalan-daemon/src/config.rs), junto al
tipo que tiene la url: la regla es suya y no de la TUI.

Cómo se saca el host de `url` (que `build` ya validó como `http://` o `https://`):

1. Fuera el esquema: lo que sigue a `://`.
2. La autoridad termina en el primer `/`, `?` o `#`; lo demás es camino, consulta o fragmento.
3. Dentro de la autoridad, fuera el userinfo: todo lo anterior a la última `@`.
4. Si el host viene entre corchetes (`[::1]:8080`), el host es lo de dentro y el puerto lo de fuera.
   Si no, el puerto es lo que sigue al primer `:`.

Es **local** si el host, en minúsculas, es `localhost`, empieza por `127.` o es `::1`. Cualquier otro host
es **remoto**. Un host que no se sepa leer cuenta como remoto: el error caro es callar que los datos salen
de la máquina; el barato, una nube de más.

No se resuelve DNS ni se comprueba que la url responda: aquí solo se lee la cadena.

## 4. El dato viaja en el evento

`EventKind::Backends` gana una lista paralela
([`v2.rs:81`](../../../src/crates/jevalan-events/src/v2.rs#L81)):

```rust
/// Nombres de los backends configurados, nunca sus urls ni claves.
Backends {
    backends: Vec<String>,
    /// De los anteriores, los que no viven en esta máquina. Nunca urls, ni hosts, ni claves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remote: Vec<String>,
},
```

- El daemon lo rellena donde ya tiene las urls delante, al anunciar los backends al abrir la conexión
  ([`ws.rs:42`](../../../src/crates/jevalan-daemon/src/ws.rs#L42)).
- `#[serde(default)]` deja que un producto v2 antiguo se siga leyendo; `skip_serializing_if` deja el cable
  igual que hoy mientras no haya remotos.
- El comentario del contrato sigue siendo verdad: viaja un hecho por nombre, no una dirección. Es un riesgo
  asumido y consciente (§9).
- Fixtures: `config/schema/fixtures/v2/backends.json` pasa a llevar `"remote":["typesafe"]`, y se añade
  `config/schema/fixtures/v2/backends_local.json` sin el campo, para cubrir al productor antiguo. Los dos han de
  pasar `every_fixture_round_trips`.

## 5. La TUI lo recuerda y lo dibuja

**Modelo.** `Topology` gana `remote: BTreeSet<String>`, que llena el reducer al recibir `BACKENDS`
([`reducer.rs:154`](../../../src/crates/jevalan-tui/src/topology/reducer.rs#L154)), y un
`pub fn is_remote(&self, name: &str) -> bool`. Un nombre remoto que no esté entre los backends se ignora:
la verdad de qué backends hay la sigue teniendo `backends`.

**Dibujo.** `NodeKind::Cloud` y su `NodeBox::cloud(...)`, en el mismo hueco que el chip (20×5), trazada con
el [`Canvas`](https://docs.rs/ratatui/latest/ratatui/widgets/canvas/index.html) que ya trae ratatui y
marcador **braille** —el mismo que usan las aristas del grafo—, así que no entra ninguna dependencia nueva.
Pintada de verdad, con la etiqueta dentro:

```
   ⣠⠖⠉⠉⠓⢦ ⡴⠋   ⠙⢦
 ⢀⡠⠇    ⠈⠉⠁     ⠸⢄⡀
⢸⠁openrouter ● up ⠈⡇
⠈⠑⢲    ⣀⡀  ⢀⣀    ⡖⠊⠁
  ⠈⠓⠦⠤⠖⠃⠉⠉⠉⠉⠈⠲⠤⠴⠚⠁
```

**Cómo se traza.** La nube es la **unión de cinco elipses** —dos bultos arriba, dos abajo y un cuerpo
ancho— y se pinta solo su **borde**: el punto del lienzo que está dentro pero tiene un vecino fuera. Así no
salen los arcos internos donde las elipses se solapan, que es lo que aparecería dibujando cinco `Circle`
seguidos. Es un `Shape` propio de unas veinte líneas, con paso de 0,5 unidades del lienzo: unas tres mil
muestras por nube y fotograma, despreciable. Elipses y no círculos porque en 20×5 un círculo lo bastante
ancho para la etiqueta sería también altísimo.

**La etiqueta.** Va en la fila central, y el `Canvas` la coloca en **celdas** —`(x - left) * (ancho - 1) /
rango`—, no en puntos: la x se calcula desde la celda que se quiere, y ese cálculo merece una prueba,
porque el `-1` es justo el detalle que se rompe al cambiar el ancho del hueco. La fila más ancha de la nube
tiene que dar el ancho de la etiqueta más una celda de aire por lado; si no cabe, se recorta como hoy. El
`● up` / `✖ down` y el color son los mismos que en el chip.

**Marcadores descartados.** Se probaron los cuatro. `HalfBlock` y `Quadrant` son los más sólidos, pero su
borde ocupa dos celdas y la etiqueta queda pegada a él (`██openrouter ● up ██`). `Octant` y `Sextant`, que
darían el trazo más limpio, viven en el bloque *Symbols for Legacy Computing Supplement* y salieron como
símbolos que no corresponden: lo avisa la propia documentación de ratatui y se comprobó en esta máquina.
Braille es más tenue, pero es el único bloque que este proyecto ya usa y el que deja aire para la etiqueta.

**Precedencia.** Remoto gana a especialista: una nube no lleva la muesca `◗` de los proveedores `exec`/`http`
([`topology.rs:379`](../../../src/crates/jevalan-tui/src/widgets/topology.rs#L379)). Que un backend remoto sea
además el especialista de una capacidad lo sigue diciendo su ficha, y `is_provider` no se toca.

## 6. El layout no se toca

La nube ocupa el mismo `Placed` que el chip (20 de ancho, 5 de alto), así que
[`layout.rs`](../../../src/crates/jevalan-tui/src/topology/layout.rs) se queda como está y los tests de
contención y de no-solape siguen valiendo. La crónica de latencia bajo el backend sigue funcionando tal cual:
`sparkline_row` solo mira que el alto sea `CHIP_H`
([`layout.rs:135`](../../../src/crates/jevalan-tui/src/topology/layout.rs#L135)).

## 7. Demo, pruebas y andamiaje

- **`--fake`**: [`fake.rs`](../../../src/crates/jevalan-tui/src/fake.rs) declara remotos `typesafe` y `openrouter`
  (los que en la config real están fuera) y local `ollama`, para que se vean las dos formas.
- **`--demo`**: los mocks son loopback, así que el daemon los clasifica locales y no hay nubes. Es lo
  honesto; para verlas, `--fake`.
- **Pruebas**:
  - `is_remote`: `localhost`, `LOCALHOST`, `127.0.0.1:8009`, `[::1]:8021`, `192.168.1.5`, `api.typesafe.ai`,
    con path, con userinfo, y una url sin host legible.
  - Daemon: el `BACKENDS` que se anuncia separa remotos de locales según su config.
  - Eventos: las dos fixtures nuevas hacen *round trip*.
  - Reducer: `BACKENDS` con `remote` marca a los suyos y solo a los suyos.
  - Widget: la nube se dibuja con su nombre y su `● up` dentro; un backend local conserva sus patillas
    (`┴`/`┬`); el cálculo de la x de la etiqueta da la celda que se pretende; y un snapshot de topología
    con una nube y un chip a la vez.
- **Puertas**: `cargo test -p jevalan-events -p jevalan-daemon -p jevalan-tui -p jevalan-edit` y
  `cargo fmt --all -- --check`. La suite del workspace entera sigue rota por la migración a manifiesto v2
  (ver `AGENTS.md` §8); no es de este cambio.

## 8. Piezas y límites

| Sitio | Qué hace | Qué no hace |
|---|---|---|
| `src/crates/jevalan-daemon/src/config.rs` | `is_remote()`: saca el host y decide | no resuelve DNS ni llama a nadie |
| `src/crates/jevalan-daemon/src/ws.rs` | rellena `remote` al anunciar los backends | no revela urls ni hosts |
| `src/crates/jevalan-events/src/v2.rs` + `config/schema/fixtures/v2/` | el campo, con su default y sus fixtures | no rompe a un productor antiguo |
| `src/crates/jevalan-tui/src/topology/{model,reducer}.rs` | recuerda quién es remoto | no decide nada por su cuenta |
| `src/crates/jevalan-tui/src/widgets/topology.rs` | dibuja la nube | no cambia medidas ni layout |
| `src/crates/jevalan-tui/src/fake.rs` | declara remotos para el escaparate | no afecta al daemon real |

## 9. Riesgos y trampas conocidas

- **El contrato se amplía.** El comentario de `Backends` promete que no viajan urls ni claves, y se mantiene;
  pero sí viaja ahora el hecho de estar fuera. Es deliberado: sin ese hecho, la TUI solo podría adivinar.
- **Un backend de la LAN sale nube.** Es lo correcto —no está en esta máquina—, pero si molesta, el override
  aditivo de §2 es el sitio.
- **El especialista remoto pierde la muesca.** Se acepta: «está fuera» informa más que «es un `exec`/`http`»,
  y la ficha de la capacidad no cambia.
- **La demo no enseña nubes.** Consecuencia de que sus mocks sean locales; el escaparate es `--fake`.
- **El trazo braille es fino.** Es el precio de que deje aire para la etiqueta: se lee mejor que el de
  medio bloque en silueta, pero peor que un contorno de una celda. Si algún día molesta, el dibujo está
  aislado en `NodeBox::cloud` y cambiar de marcador es una línea.
- **Moverse, se mueve, pero no se anima.** La nube se rasteriza en cada fotograma dentro del rect del nodo,
  así que si el nodo cambia de sitio, la nube se va con él sin trabajo extra; lo que **no** hay es
  transición: `rataflow` coloca los nodos donde se le dice y la vista los salta de golpe cuando el layout
  cambia. Animar esa recolocación es otro cambio (ver §2).
