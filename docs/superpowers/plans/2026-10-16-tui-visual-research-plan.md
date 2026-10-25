# Plan ejecutable: investigación visual de jevalan

Destinatario: Luna. Estado: listo para iniciar T00; tareas posteriores condicionadas a sus dependencias.

Spec: `docs/superpowers/specs/2026-10-16-tui-visual-research.md`.

## Contrato de ejecución

Este plan desarrolla la investigación, no autoriza una integración general en producto. Ejecutar una tarea cada vez y entregar evidencia antes de pasar su gate. No ejecutar todas las tareas a ciegas. Una tarea condicional puede terminar como aplazada con motivo; eso no bloquea el informe final.

Todas las rutas se refieren a la raíz del repositorio, no a `target/debug`. Leer AGENTS.md y RTK.md. Usar el grafo MCP para descubrir código; si no está expuesto o es insuficiente, registrar el motivo y usar búsquedas locales. Verificar símbolos antes de usarlos: las referencias de este plan son orientación, no contratos de API inventados.

No modificar flujos operativos, config/signals/, daemon, contrato de eventos, SDK, CLI pública ni persistencia. No commits, publicación, proveedores de pago ni tráfico real. No tocar cambios previos ajenos. Antes de escribir fuera de la raíz permitida por el entorno, obtener el permiso exigido por el sandbox; no confundir autorización de tarea con permiso de filesystem.

La instalación/descarga de crates para un prototipo requiere autorización explícita conforme a la spec. T03 solo consulta fuentes. Si T04 necesita una descarga no autorizada, preparar la versión exacta y el comando de prueba, solicitar esa autorización y dejar T04 pendiente; no descargar por otra herramienta.

Comentarios y textos de prototipos en español. Guía de reproducción e informe de desarrollo en inglés, según AGENTS.md. Este plan y la spec permanecen en español.

## Archivos y alcance

Crear documentos en `docs/research/tui-visual/`: `inventory.md`, `fixtures.md`, `baseline.md`, `candidates.md`, `inspector.md`, `metrics.md`, `editing.md`, `effects.md`, `decision.md`, `progress.md`.

Pruebas en paquete aislado `target/debug/tui-visual-lab/`, con `[workspace]` propio para que no se añada al workspace del producto. Cargo.toml debe declarar solo dependencias necesarias y usar rutas relativas correctas hacia crates locales cuando proceda. Su Cargo.lock se conserva con la evidencia si la prueba llega a compilar. No añadir dependencias al Cargo.toml/Cargo.lock del producto. El directorio bajo target es desechable: guardar diff o copia de fuentes y lock en `docs/research/tui-visual/artifacts/` antes de cerrar, solo para prototipos realmente ejecutados. No copiar binarios, target/ ni cachés.

Capturas en `docs/research/tui-visual/artifacts/screenshots/`; logs breves en `artifacts/logs/`. No introducir un framework de demos, benchmark ni abstracción genérica.

## Secuencia y reglas de estado

T00 → T01 → T02 → T03 → T04 → T05 → T09.

T06, T07 y T08 se evalúan tras T05 y alimentan T09 cuando proceda. Pueden aplazarse según sus gates. No paralelizar ediciones ni crear subagentes como requisito de este plan.

Cada fila de `progress.md`: ID, estado (pending/running/passed/failed/blocked/deferred), archivos, comandos y exit codes, evidencia, limitación, siguiente paso. Diferenciar passed-static, passed-headless y passed-terminal en la evidencia. Una captura renderizada con TestBackend no es una captura de terminal real.

## T00 — Preflight y límites del entorno

**Entrada:** spec y AGENTS.md. **Dependencias:** ninguna. **Escritura:** progress.md.

1. Localizar raíz con `git rev-parse --show-toplevel`; registrar `git status --short`, rama y HEAD sin cambiar nada.
2. Verificar `rustc --version`, `cargo --version`, TEMP/TMP y permisos de escritura. Desde la raíz, crear una carpeta temporal bajo una ruta permitida y comprobar creación/eliminación de un fichero propio. Nunca borrar recursivamente rutas calculadas.
3. Si se ejecuta cargo, establecer TEMP y TMP en un directorio autorizado y CARGO_TARGET_DIR en un subdirectorio autorizado. Registrar valores efectivos. No usar G: por defecto.
4. Comprobar disponibilidad de terminal interactivo y mecanismo de capturas. No iniciar editor sin terminal real. Registrar también disponibilidad del grafo MCP.
5. Consultar manifiestos actuales de tui/edit y registrar versiones declaradas. No ejecutar suite completa ni descargar dependencias en esta tarea.

**Aceptación:** raíz, HEAD, cambios previos, rutas escribibles, toolchain y límites quedan documentados. Si falta permiso, pedirlo para la acción concreta y continuar solo lecturas independientes.

**Entrega:** progress.md inicial. **Gate:** no hacer escrituras ni compilaciones en rutas no autorizadas.

## T01 — Inventario de comportamiento y datos

**Dependencias:** T00. **Escritura:** inventory.md. **Sin cambios de código.**

Leer `screens/trace.rs`, `screen.rs`, `store.rs`, `widgets/metrics.rs`, `fx.rs`, `theme.rs` en jevalan-tui; `inspector.rs`, `vista.rs`, `app.rs`, `edicion.rs`, `documento.rs`, `patch.rs` en jevalan-edit; `jevalan-events/src/v2.rs` y tests conectados.

1. Trazar evento → Store → pantalla y tecla → estado → render. Registrar símbolos y rutas con líneas actuales.
2. Enumerar datos reales disponibles para NodeEnd.answer, NodeAudit.config/signals/rule, errores y BackendStats. No asumir que exista el payload completo de la petición.
3. Registrar foco, selección, scroll, resize, Unicode y validación existentes. Revisar si timeline usa el scroll al renderizar: lectura inicial muestra que actualiza self.scroll pero construye Table sin estado de desplazamiento. Tratarlo como observación estática hasta reproducir.
4. Revisar edición: lectura inicial muestra push/pop al final en Inspector; confirmar el enrutamiento de teclas antes de concluir qué acciones faltan.
5. Identificar tests reutilizables, snapshots y helpers sin crear equivalentes.

**Aceptación:** tabla con capacidad, código, comportamiento observado, limitación, prueba que la confirma y estado de verificación. Si un dato no existe, marcar unavailable; no ampliar eventos.

**Gate:** elegir un payload real que pueda inspeccionarse sin cambios de protocolo. Si ninguno sirve, cerrar investigación del árbol como bloqueada por datos y pasar a T09.

## T02 — Fixtures y referencia reproducible

**Dependencias:** T01. **Escritura:** fixtures.md, baseline.md y artifacts/. No cambios al producto.

Definir casos con ID y valores esperados:

- F01: NodeEnd con objeto anidado (6 niveles), array de 20 elementos, claves repetidas en ramas distintas, null, false, 0 y cadenas vacías; valor objetivo `objetivo-ñ-42`.
- F02: texto de 300 caracteres y caracteres `ñ`, `漢`, `🙂`; debe poder consultarse íntegro aunque no quepa en una línea.
- F03: NodeAudit con varias señales y rule=Some(1); la interfaz debe mostrar regla 2 si conserva la convención actual.
- F04: nodo iniciado sin cierre y otro con error; no inventar respuesta para ninguno.
- F05: timeline de 120 eventos, secuencias estables y un evento objetivo al final.
- F06: backends A y B con medias conocidas (100 y 300 ms), errores conocidos y C sin muestras. Definir tiempos y contar llamadas/respuestas según el Store real, no según una suposición.
- F07: instructions con tres líneas y un campo CEL válido; partir de fixture de tests existente copiada, nunca del flujo operativo para editarlo.

Crear datos con constructores del contrato actual y tiempos `Instant` derivados de un origen fijo. No serializar Instant como timestamp de pared. Reutilizar helpers cuando estén accesibles; mantener datos sintéticos claramente etiquetados.

Para baseline, usar binario existente y --fake solo donde reproduzca el caso. Para casos no alcanzables desde --fake, documentar una reproducción headless que instancie Ctx/Store y Screen actuales en el lab, sin cambiar el generador del producto. No afirmar que el binario real mostró una fixture que nunca recibió.

**Capturas:** `baseline-Fxx-80x24.png`, `baseline-Fxx-120x40.png`, `baseline-Fxx-160x50.png`; no exigir combinaciones irrelevantes, enumerar cuáles se hicieron y por qué. Registrar comando, dimensiones, teclas, resultado esperado y observado.

**Aceptación:** fixtures deterministas y expectativas explícitas; baseline permite repetir las tareas de F01/F02/F05/F07. Si no hay terminal, preparar guion manual, marcar pendiente y avanzar a análisis técnico sin declarar validación visual.

## T03 — Viabilidad de candidatos prioritarios

**Dependencias:** T01. **Escritura:** candidates.md. **Solo lectura local/web.**

Investigar tui-tree-widget, tui-scrollview, ratatui-textarea y tui-bar-graph. Para cada uno consultar repositorio oficial, docs de versión y Cargo.toml publicado: URL y fecha, versión exacta, Ratatui requerido, MSRV, licencia, dependencias/features, foco/teclado y actividad reciente. No usar estrellas como prueba de calidad.

Comparar contra JSON con Paragraph/scroll, BarChart nativo y el inspector existente. Clasificar compatible-declared, incompatible o unknown; compiled solo después de T04. Revisar tui-pantry/Opaline/tui-nodes únicamente para registrar deferred salvo que T01 demuestre una necesidad concreta. No sustituir rataflow.

**Aceptación:** cada candidato prioritario tiene alternativa, coste estimado en archivos/comportamientos y fuente primaria por afirmación. Unknown debe conservarse si no hay evidencia.

**Gate:** seleccionar como máximo un candidato de árbol compatible declarado para T04. Si ninguno encaja, probar solo alternativa nativa y recomendar aplazar la biblioteca.

## T04 — Laboratorio aislado: JSON frente a árbol

**Dependencias:** T02 y T03. **Escritura:** paquete lab y inspector.md. **Descargas:** solo autorizadas.

1. Crear paquete mínimo ejecutable `tui-visual-lab`; usar Ratatui 0.30 y dependencias exactas seleccionadas. No construir shell/router/framework.
2. Una sola pantalla con cabecera de fixture/evento, cuerpo y ayuda. Tab alterna JSON/árbol; arriba/abajo navegan; izquierda/derecha contraen/expanden en árbol y desplazan horizontalmente en JSON; PageUp/PageDown navegan páginas; q sale. Mostrar teclas en pantalla.
3. Ambos modos reciben el mismo serde_json::Value derivado del evento real. No parsear detail()/answer_text() para reconstruir estructura. Identidad de elementos por ruta completa con tipo/índice, no solo nombre de clave.
4. JSON debe ofrecer scroll vertical/horizontal acotado. Árbol debe permitir consultar valor largo completo: panel de detalle desplazable para elemento seleccionado. No confundir colapsar con truncar.
5. Conservar fixture, contexto y selección cuando tenga sentido al alternar. Al cambiar fixture, resetear explícitamente estado; al resize mantener selección válida. Manejar área 0x0/1x1 sin panic mediante TestBackend.
6. Restaurar terminal al salir y ante error usando mecanismos de Ratatui ya existentes. Sin daemon ni red en ejecución.

**Tests mínimos:** rutas únicas para claves iguales en ramas distintas; null/false/0/vacío diferenciados; valor Unicode completo; scroll limitado con contenido vacío/corto/largo; selección válida al cambiar fixture; render headless pequeño sin panic. No testear internals del crate ajeno.

**Comandos desde raíz:** `cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml` y `cargo run --manifest-path target/debug/tui-visual-lab/Cargo.toml`. Registrar comandos reales, lock y exit codes. Comprobar fmt solo del paquete aislado.

**Aceptación:** ambos modos compilan y muestran F01/F02/F03 sobre los mismos datos; tests propios pasan; workspace y lock de producto intactos. Documentar toda incompatibilidad real.

**Gate:** si la biblioteca obliga a cambiar Ratatui del producto, descartarla en esta investigación; no migrar dependencias.

## T05 — Comparación del inspector y gate de integración

**Dependencias:** T04. **Escritura:** inspector.md, baseline.md y capturas.

Ejecutar en terminal real: localizar F01.objetivo, distinguir null/false/0/vacío, acceder al final de F02, encontrar rule de F03. Registrar teclas/pasos en JSON y árbol con mismo inicio. Hacer una pasada de familiarización y una medida por modo; alternar orden entre tareas. No extrapolar un estudio de usuarios desde una persona.

Verificar 80x24/120x40/160x50, resize con rama abierta, q y navegación sin ratón. Solicitar al usuario observaciones sobre legibilidad y contexto; si no responde, dejar pendiente la valoración humana, no inventarla ni bloquear pruebas headless independientes.

**Aceptación:** resultados por tarea y modo, capturas `inspector-{json|tree}-Fxx-WxH.png`, incidencias, coste y recomendación. Decidir reuse-native/integrate-candidate/defer/reject. Una ventaja estética sin mejora funcional no basta.

**Gate:** no integrar en TraceScreen. Describir futura unión selección → evento por identidad estable; el índice de una línea agregada de path_lines no se equipara automáticamente al índice de eventos. Si queda pendiente terminal/usuario, recomendación provisional.

## T06 — Comparación de métricas (condicional)

**Dependencias:** T05 con decisión documentada; T01 debe demostrar necesidad de comparación simultánea. **Escritura:** metrics.md y un ejemplo de lab.

Si no hay necesidad demostrada, registrar deferred y acabar. Si procede, una vista por métrica usando F06: llamadas, errores, media en ms. Etiquetar acumulados desde inicio y tamaño de muestra cuando esté disponible; C debe mostrar sin datos, nunca 0 ms. No agregar percentiles, tasas ni ventanas que Store no proporcione.

Probar BarChart nativo primero. Probar tui-bar-graph solo si ofrece una ventaja concreta, compatible y descargable con autorización. Escala y datos idénticos. Tests: valores esperados, backend sin muestras y ausencia de división por cero.

**Aceptación:** se identifica B como mayor latencia sobre fixture; valores/unidades correctos a 80x24 y 120x40; comparación y coste documentados. Si nativo basta, terminar sin añadir crate.

## T07 — Prueba de edición multilinea (condicional)

**Dependencias:** T05; necesidad confirmada en T01. **Escritura:** editing.md y ejemplo aislado del lab. Producto solo lectura.

Comparar F07 con inspector actual y ratatui-textarea si es compatible. Contrato del ejemplo: Ctrl+Enter confirma; Esc cancela; Enter inserta salto; flechas mueven cursor; Backspace borra sin romper Unicode. Copiar valor original al iniciar; confirmar devuelve String; cancelar devuelve el original. No guardar a disco desde el widget.

Reutilizar validación existente en una copia temporal cuando su API pública lo permita. Si requiere modificar APIs, no hacerlo: registrar prueba de validación como pendiente y usar tests existentes de Borrador como evidencia separada. No crear validador CEL alternativo.

**Tests:** inserción en medio de texto Unicode, varias líneas, cancelar conserva original, confirmar devuelve texto exacto. Comprobar que borrador inválido sigue sin guardarse mediante test existente o prueba en copia temporal, nunca sobre flujo operativo.

**Aceptación:** operación y semántica de confirmación/cancelación demostradas; coste de adaptar teclas del editor documentado. No cambiar las teclas públicas de jevalan edit en esta tarea.

## T08 — Efectos y herramientas secundarias (evaluación acotada)

**Dependencias:** T05. **Escritura:** effects.md. Sin nuevas dependencias.

Revisar efectos existentes para denegación, alta/baja y caída de backend. Preparar secuencia determinista y guion off/events/full. Comprobar texto/estado legibles mientras ocurre y después; modo off debe comunicar el mismo hecho. No usar capturas como prueba de movimiento: registrar observación en terminal o pendiente.

No ampliar efectos en producto. tui-pantry solo merece prueba futura si el lab mínimo no permite revisar estados con suficiente facilidad. Opaline solo si existe requisito de temas; tui-nodes solo ante limitación concreta de rataflow. Registrar motivo individual para aplazar.

**Aceptación:** cada herramienta secundaria tiene decisión y motivo; efectos con evidencia o limitación explícita. Sin decoraciones nuevas.

## T09 — Informe y propuesta de primer cambio

**Dependencias:** T05 concluida o bloqueo documentado; T06/T07/T08 terminadas o aplazadas. **Escritura:** decision.md, progress.md y artifacts/.

1. Consolidar por candidato: problema, alternativa nativa, resultado, coste, verificación, decisión y riesgo.
2. Elegir como máximo una primera mejora de producto, o ninguna. Describir comportamiento antes/después, archivos, callers afectados, tests, teclado, accesibilidad y retirada. No implementar esa mejora todavía.
3. Archivar fuentes pequeñas del lab, lock, fixtures y comandos reales. Verificar que alguien puede reconstruirlo sin datos privados ni rutas personales. No archivar dependencias descargadas.
4. Revisar diff del producto: sin cambios involuntarios a Cargo.lock, eventos, daemon, flows o signals. Registrar git status final y distinguir cambios previos.
5. Enumerar qué pasó en terminal, qué pasó headless, qué se revisó estáticamente y qué no se comprobó.

**Aceptación:** informe sostiene una decisión revisable y reproducible. Nada se marca como integrado; compatible-declared no se convierte en compiled sin log. No hay porcentaje de mejora sin medida comparable.

## Instrucción de arranque para Luna

Lee AGENTS.md, la spec y este plan. Ejecuta T00 y T01. Crea progress.md e inventory.md con evidencia del checkout actual. No instales crates ni cambies producto. Continúa T02/T03 cuando sus entradas estén disponibles; detente en los gates que requieren permiso o evidencia de terminal. Cada entrega debe indicar tareas terminadas, archivos, verificaciones reales y siguiente tarea habilitada. No sustituyas evidencia pendiente por suposiciones.
