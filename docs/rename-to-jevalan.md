# Renombrar el proyecto: `jevalon` → `jevalan`

Decidido el 2026-10-11. Motivo: `jevalon.com` está registrado y aparcado, `github.com/jevalon`
lo tiene un usuario inactivo, y el nombre es **inventado y sin significado** — así que no hay
nada semántico que preservar. `jevalan` conserva la raíz `jev`, la longitud, la sílaba tónica
(`/xe-ˈba-lon/` → `/xe-ˈba-lan/`, cambia una vocal final) y da el juego completo de
identificadores libres.

Este documento y [`scripts/rename-to-jevalan.ps1`](../scripts/rename-to-jevalan.ps1) son
**artefactos de la transición**: bórralos cuando el rename aterrice.

## Estado de la ejecución (2026-10-11)

Hecho, en la rama `rename/jevalan`:

| Paso | Resultado |
|---|---|
| Commit de punto de control | `WIP: retirada del arbol Go, migracion a manifest v2…` — 102 ficheros, 5.828 borrados (el árbol Go entero) |
| Rename | 144 ficheros reescritos, 1.973 sustituciones, y los 9 directorios de crate renombrados |
| Instantáneas de insta | hubo que renombrarlas aparte: se llaman como la ruta del módulo del test (`jevalon_tui__…snap`), así que sin eso los tests fallarían por el rename y no por el código |
| Gate en vivo | verificado **después** del cambio: `/healthz` responde `ok` y `POST /v1/hub` resuelve `tool.risk` con `provider.id = jevalan-flow`. El namespace nuevo no rompe la resolución porque la clave del registro es el nombre del fichero (`tool.risk`), no el identificador global |
| Carpeta raíz | **sin tocar**: `E:\workspace\personal\jevalon` sigue llamándose así |

Dos avisos que salieron al ejecutarlo:

- El veredicto del gate fue `ask` con `source: fail-mode` y motivo «el modelo local no respondió»:
  **kev está caído**, y es preexistente, no efecto del rename. En modo sombra no bloquea nada.
- `jevalan.com` ya está reservado, así que el namespace `dev.jevalan` deja de corresponder a un
  dominio propio. Si importa, lo correcto sería `com.jevalan`; el namespace es una etiqueta, no
  una URL, así que funcionalmente da igual.

Queda pendiente: **proyectos hermanos y configs de hooks** (fases 2 y 2b) y la publicación
(fase 3). Los enlaces de este documento a `crates/jevalon-*` quedaron obsoletos a propósito
—el runbook es un artefacto de la transición y se borra al final—.

## Fase 2 — hecha

| Paso | Resultado |
|---|---|
| Binario | `%LOCALAPPDATA%\jevalan\bin\jevalan.exe` (release); `jevalan --version` → `jevalan 0.1.0` |
| Directorio de datos | `%LOCALAPPDATA%\jevalon` → `%LOCALAPPDATA%\jevalan`, **fusionado**, no recreado: los 372 KB de `shadow.jsonl` se conservan |
| Tarea programada | `jevalon-daemon` eliminada; `jevalan-daemon` creada (AtLogOn, Interactive, Limited) y **Running** |
| Gate | `/healthz` → `ok`; la capacidad carga: `capacidad cargada: tool.risk v1 (flow: jevalan-flow)` |
| Hooks | `~/.claude/settings.json` y `~/.config/crush/crushrc` apuntan al binario nuevo; cero `jevalon` en las tres configs |
| Plugin de DSH | Directorio `dsh-plugin-jevalan`, enlace del perfil rehecho con `pnpm install`, enlace viejo (`dsh-plugin-jevalon-gate`, un *junction* colgante) borrado |
| Scout | Contenido renombrado **pero el directorio no**: escribir y borrar dentro funciona y renombrar el directorio no, así que lo retiene un proceso que lo tiene como cwd. Descartado Crush —su base de datos ahí no está abierta y no se toca desde las 7:42—: lo más probable es una terminal o el Explorador. Su test afirma `jevalan-hub-scout`, así que ahora mismo falla. Se acaba con [`scripts/finish-rename.ps1`](../scripts/finish-rename.ps1), que hace en un paso los dos renombrados que quedan: el scout y la carpeta raíz |

Lo que sigue con el nombre viejo, y **por qué es correcto** que siga: `crush.db` y `crush.db-wal`
(SQLite: una sustitución ciega lo corrompería, y son registros de sesiones pasadas),
`crush.log` (regla: los `.log` no se reescriben), `.serena/cache/go/*.pkl` (binarios de caché
regenerable), `bin/jevalan.exe` (un binario se reconstruye, no se reescribe) y
`pruebas/decisiones.jsonl` (registro de decisiones ya tomadas).

### Un aviso que salió al cambiar el binario

El gate contesta `deadline_exceeded` porque **kev no responde**: el puerto 8009 está abierto
pero no contesta dentro de los 5.000 ms del plazo, y laya (8021) está cerrado. No lo causa el
rename —es el estado que se arrastra desde que Kev y Laya se movieron a `G:`—, pero conviene
saber que el flujo y el plazo están **empatados a 5.000 ms**, así que el veredicto baila entre
`ask` (fail-mode) y `error` (deadline) según quién gane la carrera. Eso sí es frágil de verdad.

## Fase 2b y 3 — lo que queda

El 2026-10-11, con el rename ya aplicado y compilando, resultó que **otra sesión estaba
commiteando en la misma rama** (`rename/jevalan`): entre `acfcb91` y `dc524fd` aparecieron dos
commits suyos (`fix(servers): …`) y tenía `crates/jevalan-lab/tests/lab.rs` a medias. Ahí se
paró, por acuerdo: dos agentes escribiendo en el mismo árbol hacen irrevisable cualquier diff.

Antes de seguir, comprueba que no queda nadie trabajando:

```powershell
git -C E:\workspace\personal\jevalon status --porcelain --untracked-files=no   # limpio
Get-Process cargo,rustc -ErrorAction SilentlyContinue                          # ninguno
git -C E:\workspace\personal\jev\jevalon-hub-scout status --porcelain          # limpio
```

Y luego, **con el harness cerrado** (renombrar el plugin deja su enlace colgando hasta el
`pnpm install`, y sin el harness cerrado eso afecta al gate de la propia sesión):

```powershell
cd E:\workspace\personal\jevalon

# 1. Binario nuevo en release, y la copia estable con el nombre nuevo
cargo build --release -p jevalan
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\jevalan\bin" | Out-Null
Copy-Item target\release\jevalan.exe "$env:LOCALAPPDATA\jevalan\bin\jevalan.exe" -Force

# 2. Proyectos hermanos y configs de hooks (contenido, nombres de fichero y directorios)
pwsh scripts\rename-to-jevalan.ps1 -Apply `
  -RaicesAdicionales 'E:\workspace\personal\jev' `
  -ExtraExclude 'kev','laya','jev-awesome' `
  -FicherosExternos "$env:USERPROFILE\.claude\settings.json",
                    "$env:USERPROFILE\.config\crush\crushrc",
                    "$env:USERPROFILE\.dsh\profiles\desktop\package.json",
                    "$env:USERPROFILE\.dsh\profiles\desktop\pnpm-lock.yaml"

# 3. Rehacer el enlace del plugin en el perfil de DSH
Set-Location "$env:USERPROFILE\.dsh\profiles\desktop"; pnpm install

# 4. Directorio de datos (daemon.json, shadow.jsonl, serve.log, servers/)
Move-Item "$env:LOCALAPPDATA\jevalon" "$env:LOCALAPPDATA\jevalan"

# 5. Tarea programada: captura la definición actual ANTES de borrarla
Export-ScheduledTask -TaskName jevalon-daemon | Out-File "$env:TEMP\jevalon-daemon.xml"
Stop-ScheduledTask       -TaskName jevalon-daemon
Unregister-ScheduledTask -TaskName jevalon-daemon -Confirm:$false
# ...y recrearla como `jevalan-daemon`, con el exe y el cwd nuevos (la definición exportada
#     dice el disparador, el usuario y los argumentos exactos)

# 6. Comprobar
jevalan tui ; jevalan shadow report
```

`laya`, `kev` y `jev-awesome` se excluyen a propósito: son los servidores de modelos locales y
el catálogo del ecosistema, no llevan el nombre del proyecto en ninguna parte, y arrastrar sus
entornos virtuales hace que el recorrido tarde minutos en vez de segundos.

## Qué se renombra y qué no

| Se renombra | No se toca |
|---|---|
| Los 9 crates `jevalon-*` y sus directorios | `jev` a secas: `jev-hub/0.1`, `local.jev`, «nodos Jev», `jev lab` |
| El binario (`name = "jevalon"`) y su `about` de clap | `docs/legacy-go-local-development.md` — es el registro escrito del árbol Go |
| Las variables `JEVALON_*` | El plan Go `2026-05-10-jevalon.md` y `2026-05-11-tui-architecture.md` |
| La cabecera `X-Jevalon-Client` → `X-Jevalan-Client` | [idea.md](idea.md) — la nota fundacional, donde el nombre es un hecho histórico |
| Los namespaces `dev.jevalon` → `dev.jevalan` | [remove-go.ps1](../remove-go.ps1) — acta de una operación ya hecha |
| El directorio de datos `%LOCALAPPDATA%\jevalon` | El historial de git |
| Docs vivos, `Cargo.lock`, `sdk-ts/package.json` | El nombre de la **carpeta raíz** del repo (véase «Lo que no se hace») |
| Los proyectos hermanos en `E:\workspace\personal\jev`: `dsh-plugin-jevalon` y `jevalon-hub-scout` | `C:\Users\negrero\.dsh\storages\session_projcache\**` — el histórico de conversaciones |
| Las configs de hooks: `~/.claude/settings.json`, `~/.config/crush/crushrc` | Cualquier `decisiones.jsonl`: es un registro de decisiones ya tomadas |
| El enlace del perfil de DSH (`~/.dsh/profiles/desktop/{package.json,pnpm-lock.yaml}`) | `.git`, `target`, `node_modules`, `.superpowers` |

`flows/*.yaml` no contiene el nombre en ninguna parte, así que **el flujo que decide de verdad
(`flows/tool-risk-local.yaml`, AGENTS.md §9) no cambia**.

## Inventario medido

| Ámbito | Ocurrencias |
|---|---|
| `*.rs` | 322 |
| `*.md` | 1.397 |
| `*.toml` + `Cargo.lock` | 38 |
| `*.yaml` / `*.json` / `*.ts` / `*.ps1` | 37 |
| **Total** | **~1.800** |

No hay `.github/`: **no hay CI que actualizar**. Los 9 paquetes de `Cargo.lock` se reescriben
con el resto (el fichero se regenera igualmente en el siguiente build).

Fuera del repo hay **76 coincidencias más**, repartidas así:

| Ámbito | Qué es |
|---|---|
| `E:\workspace\personal\jev\dsh-plugin-jevalon\` | El plugin de DSH que pregunta `tool.risk` en cada llamada a herramienta |
| `E:\workspace\personal\jev\jevalon-hub-scout\` | Repo de análisis independiente (13 veredictos, `data/assessments.json`, sitio generado) |
| `~/.claude/settings.json` | El hook `PreToolUse` de Claude Code, con la ruta absoluta del `.exe` |
| `~/.config/crush/crushrc` | La línea `hook add PreToolUse --name jevalon …` de Crush |
| `~/.dsh/profiles/desktop/` | El enlace `dsh-plugin-jevalon-gate → E:/workspace/personal/jev/dsh-plugin-jevalon` |
| `~/.dsh/storages/workspace.json` | El registro del workspace: `path` y `title` |

## Nota sobre `jevalon.com` (por qué no se compra)

Se examinó la hipótesis de que el dominio se registrara a raíz de este proyecto. El registro
(RDAP de Verisign) dice:

| Dato | Valor |
|---|---|
| Registrado | **2026-10-06 08:11:23 UTC** — cinco meses después del primer plan del proyecto |
| Expira | 2027-10-06 (un año) |
| Registrador | Squarespace Domains II LLC |
| DNS | Cloudflare, **con DNSSEC firmado** |
| Página | «We're under construction» de Squarespace |
| `jevalon.net`, `.org`, `.io` | libres |
| Registrante | oculto por privacidad |

**El perfil no es de aparcador profesional**: cogió sólo el `.com` dejando libres `.net`, `.org`
y `.io`, activó DNSSEC y tiene un Squarespace a medio publicar. Eso es una persona montando algo.
No habrá venta barata: se descarta comprarlo.

Y no hay rastro de filtración: el repo **nunca ha tenido remoto** (`.git/config` sólo tiene
`[core]`), no hay crate ni paquete npm ni repo público con ese nombre, y no hay traza de una
búsqueda previa del dominio en los históricos de sesiones ni en el de PowerShell. Además el
string ya lo habían acuñado otros sin relación: `github.com/jevalon` (usuario de 2021, nunca
usado) y `github.com/jevolon` (2024).

Conclusión: **casualidad**, y el espacio de nombres "brandables" es mucho más estrecho de lo que
parece —`jevalon` es `jev` + Avalon, y Avalon es un imán—, así que las colisiones son más
frecuentes de lo que la intuición sugiere. Lección para la próxima: comprobar disponibilidad por
**RDAP/WHOIS oficial**, no por la caja de búsqueda de un registrador, y registrar el dominio
**antes** de escribir el nombre en el código.

## Fase 0 — Reservar (sólo tú puedes)

Nada de esto lo puede hacer un agente: hace falta tu cuenta y tu tarjeta. Orden pensado para
que lo irreversible se asegure primero.

| Qué | Dónde | Coste | Nota |
|---|---|---|---|
| `jevalan.dev` (canónico) | Cloudflare Registrar, Porkbun… | ~12 €/año | Coherente con el namespace `dev.jevalan` |
| `jevalan.com` (defensivo, redirige al `.dev`) | El mismo registrador | ~12 €/año | Verifica el precio: NXDOMAIN **no** prueba que esté libre ni que no sea premium |
| Organización `jevalan` en GitHub | github.com/organizations/new | gratis | Da `github.com/jevalan`. Las orgs no se liberan: esto es lo único que no podrás comprar después |
| Org/usuario `jevalan` en npm | npmjs.com | gratis | Necesario para poseer el scope `@jevalan` — [sdk-ts/package.json](../sdk-ts/package.json) publica como `@jevalon/sdk` |
| crate `jevalan` en crates.io | — | — | **No hay reserva.** Publicar un vacío va contra su política de *name squatting*, y un nombre publicado **no se libera jamás** (yank sí, borrado no). Se publica la versión real, en la Fase 3 |

Antes de pagar los dominios, si vas a comercializar: mira `jevalan` en TMview/EUIPO, clases 9 y
42. La búsqueda web no encontró nada en software (sí una «Jeovalan S.L.» española — nombre
distinto — y un `jevlang` en PyPI, sin relación).

Opcional: los placeholders en npm se toleran, pero para un scope no hacen falta: crear la org
ya reserva el nombre.

## Fase 1 — El rename en el repo

Primero el baseline, porque `cargo test --workspace` **ya viene rojo** (AGENTS.md §8):

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-target'   # AGENTS.md §2
cargo test --workspace 2>&1 | Select-String 'test result:' | Set-Content $env:TEMP\baseline.txt
git status                     # tiene que estar limpio, o el diff es ilegible
git switch -c rename/jevalan
pwsh scripts/rename-to-jevalan.ps1            # enseña qué haría
pwsh scripts/rename-to-jevalan.ps1 -Apply
cargo build --workspace
cargo test --workspace 2>&1 | Select-String 'test result:' | Set-Content $env:TEMP\despues.txt
Compare-Object (Get-Content $env:TEMP\baseline.txt) (Get-Content $env:TEMP\despues.txt)
```

Si el árbol está sucio por la migración a manifest v2, **commitea o guarda eso primero**: el
rename tiene que ser un commit propio de ~1.800 sustituciones, no una bola de nieve.

El script respeta BOM y finales de línea (lee y escribe bytes), y como los dos nombres miden 7
caracteres ninguna sustitución desplaza offsets ni números de línea.

## Fase 2 — Fuera del repo (la máquina)

Esto es lo que de verdad se rompe, y ninguna herramienta lo arregla por ti. **El hook
`tool.risk` decide de verdad** para Claude Code y para el plugin de DSH (AGENTS.md §9), así que
hazlo cuando no dependas del hook, y en este orden:

1. `Stop-ScheduledTask jevalon-daemon`
2. `Get-Process jevalon` — mata lo que quede (un `serve` lanzado a mano, por ejemplo)
3. Aplicar la Fase 1 (rama + commit)
4. `cargo build --release -p jevalan` y `pwsh scripts/update-installed-binary.ps1` — el
   contenido de ese script ya apunta a `%LOCALAPPDATA%\jevalan\bin\jevalan.exe` (el rename lo
   reescribe; su nombre de fichero no lleva el nombre del proyecto)
5. **Mover el directorio de datos**: `%LOCALAPPDATA%\jevalon` → `%LOCALAPPDATA%\jevalan`.
   Ahí viven `daemon.json` (descubrimiento), `shadow.jsonl` (el registro sombra),
   `serve.log` y `servers/`. Vale la pena moverlo, no recrearlo: es el histórico que alimenta
   `jevalan shadow report`.
6. **Recrear la tarea programada** `jevalan-daemon`: nombre, `cwd` y ejecutable cambian.
   Ojo: la tarea vive fuera del repo y `old` apunta a la ruta antigua.
7. `~/.claude/settings.json` → la entrada `PreToolUse` que invoca `jevalon.exe`.
8. El `crushrc` del hook de Crush → `--name jevalon` y la ruta del `.exe`.
   Ver [claude-code-hook-install.md](claude-code-hook-install.md) y
   [crush-hook-install.md](crush-hook-install.md), que el rename reescribe pero cuyo
   contenido describe el estado *instalado*, no el repo.
9. La config del plugin de DSH que pregunta por `tool.risk`.
10. `.env`, y las variables `JEVALON_*` del entorno de usuario. `[lab/config.yaml](../lab/config.yaml)`
    y las demás configs se renombran solas (`token_env` viaja con ellas), pero **el valor**
    está en tu `.env` y en tu entorno.
11. `Start-ScheduledTask jevalan-daemon`, y comprobar:
    `jevalan tui`, `jevalan shadow report`, y el hook en modo sombra.

## Fase 2b — Los proyectos hermanos y las configs de hooks

El script cubre esto con `-RaicesAdicionales` y `-FicherosExternos` (véanse los ejemplos de su
cabecera). Pero antes hay que entender **qué está atado a qué**: hay cuatro acoplamientos que
rompen en silencio si se cambia un lado y no el otro.

| Acoplamiento | Un lado | El otro | Si se cambia sólo uno |
|---|---|---|---|
| **Cabecera `x-jevalon-client`** | [crates/jevalon-daemon/src/proxy.rs:32](../crates/jevalon-daemon/src/proxy.rs#L32) la lee | `dsh-plugin-jevalon/index.js:95` la envía | La TUI pierde el nombre del cliente y lo pinta como `unknown` — el fallo que el plugin existe para evitar |
| **Motivo `jevalon/tool.risk:`** | [crates/jevalon/src/hook.rs:216](../crates/jevalon/src/hook.rs#L216) | `dsh-plugin-jevalon/index.js:152,155` | Cosmético, pero los dos textos dejan de coincidir |
| **Enlace del perfil de DSH** | `~/.dsh/profiles/desktop/package.json` apunta a `…/jev/dsh-plugin-jevalon` | El directorio real | El plugin **deja de cargarse** y el gate `tool.risk` desaparece sin decir nada |
| **Directorio del scout** | `jevalon-hub-scout/tests/json.test.mjs:17` **afirma** `ROOT.endsWith("jevalon-hub-scout")` | El directorio | El test falla si se renombra uno solo de los dos |

Otros dos detalles:

- El plugin escribe su registro en `<workspace>/.dsh-jevalon/decisiones.jsonl`. Renombrar el
  directorio **no migra los registros viejos**: se quedan bajo el nombre antiguo. Es lo
  correcto —son decisiones ya tomadas—, pero conviene saberlo.
- `jevalon-hub-scout/data/assessments.json` es dato generado a partir del análisis. Se renombra
  por coherencia; si el generador lo reescribe, el texto volverá a lo que digan sus fuentes.

Tras renombrar el directorio del plugin hay que **rehacer el enlace del perfil**:

```powershell
cd $env:USERPROFILE\.dsh\profiles\desktop
pnpm install          # el lockfile ya sale renombrado; esto lo hace efectivo
```

### El aviso serio

**Esta sesión depende de dos de las piezas que se renombran aquí.** El plugin
`dsh-plugin-jevalon-gate` es lo que consulta `tool.risk` antes de cada herramienta en el propio
harness, y el registro de workspaces (`~/.dsh/storages/workspace.json`) apunta a
`E:\workspace\personal\jevalon`. Renombrar el directorio del plugin o la carpeta raíz **desde
dentro de una sesión** deja el gate a medias. Hazlo con el harness cerrado, o asume que el gate
—y quizá la sesión— se caen a mitad.

## Fase 3 — Publicar

Sólo con el rename ya commiteado, para que el `Cargo.toml` diga `jevalan`:

**Antes hay un bloqueante que no tiene nada que ver con el nombre**: ningún `Cargo.toml` declara
`version` en sus dependencias internas (son `path = "../jevalon-daemon"` a secas) y ninguno
lleva `publish = false`. Cargo **rechaza publicar** un paquete cuyas dependencias de path no
lleven versión. Para que `cargo install jevalan` funcione desde crates.io hay que añadir
`version = "0.1.0"` (o `.workspace = true` con la versión en el workspace) a las nueve
dependencias internas, y decidir a la vez cuáles de los nueve crates son públicos.

```powershell
cargo login                                   # token de crates.io
# En orden de dependencias: events, flow, hub, daemon, tui, edit, lab, servers, jevalan
foreach ($p in 'jevalan-events','jevalan-flow','jevalan-hub','jevalan-daemon','jevalan-tui',
               'jevalan-edit','jevalan-lab','jevalan-servers','jevalan') {
    cargo publish -p $p
}
cd sdk-ts; npm publish --access public         # @jevalan/sdk
git remote add origin git@github.com:jevalan/jevalan.git; git push -u origin main
```

`cargo publish` es lo único de todo esto que **no tiene vuelta atrás**: un nombre publicado no se
libera nunca, ni siquiera con `yank`.

## Rollback

Barato y determinista: los dos nombres miden lo mismo y la sustitución es literal, así que la
inversa es exacta.

```powershell
git switch main            # la rama rename/jevalan queda aparcada
# y en la máquina: mover %LOCALAPPDATA%\jevalan de vuelta y recrear la tarea
```

Si ya publicaste el crate, el rollback del nombre público deja de ser gratis: `jevalan` en
crates.io se queda tomado por ti para siempre.

## Lo que no se hace

- La **carpeta raíz del repo** ya no es intocable: se renombra con
  [`scripts/rename-root-folder.ps1`](../scripts/rename-root-folder.ps1), que además pone al día la
  tarea del daemon. Lo que sí sigue siendo cierto es que **no se puede hacer desde dentro de una
  sesión**: mientras el harness vive, esa carpeta es su directorio de trabajo y Windows no deja
  renombrarla. Y que hay que tocar lo que apunta a la ruta absoluta: la tarea programada (su
  `WorkingDirectory`, que es justo lo que arregla el script) y el registro de workspaces del
  harness (`~/.dsh/storages/workspace.json`, que se corrige solo al abrir la carpeta nueva).
- No comprar `jevalon.com` al que lo aparca: nos estamos mudando de nombre.
- No publicar crates vacíos «para reservar».
- No tocar `target/`, `.git/`, `node_modules/`, `.superpowers/` ni los planes del árbol Go.
- **No tocar `~/.dsh/storages/session_projcache/`**: es el histórico de conversaciones (la
  mayoría de las 102 coincidencias del árbol `.dsh` están ahí). Reescribirlo falsificaría lo
  que se dijo.
- No tocar ningún `decisiones.jsonl`: es un registro de decisiones ya tomadas.
- No editar `pnpm-lock.yaml` a mano más allá de la sustitución: para eso está `pnpm install`.

## Riesgos

| Riesgo | Mitigación |
|---|---|
| El rename toca ~1.800 sitios y el árbol ya está a medio migrar (AGENTS.md §8) | Rama propia, commit propio, baseline de tests antes y después |
| El hook `tool.risk` deja de decidir mientras dure | Hacerlo fuera de horario de uso; el hook cae a su comportamiento permisivo por diseño |
| Un daemon viejo sigue vivo y el nuevo no encuentra `daemon.json` | Parar tarea y procesos antes (paso 1-2 de la Fase 2) |
| `cargo test` ya venía rojo y se atribuye al rename | `Compare-Object` del baseline; nunca juzgar por «pasa/no pasa» |
| Los fixtures `schema/fixtures/v2/*.json` llevan `"provider":"jevalon-flow"` y son contrato | Se renombran por coherencia; si algún test compara bytes, revisar ese test |
