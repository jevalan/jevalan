# Investigación de la capa visual de jevalan

Estado: propuesta de investigación. Fecha: 2026-10-16.

## Objetivo

Determinar qué componentes de awesome-ratatui mejoran la comprensión de decisiones, la navegación por trazas y la edición de flujos, con el menor coste de integración. El resultado será una decisión por candidato: reutilizar, integrar, aplazar o descartar. Esta spec no propone integrar todos los componentes.

Fuente inicial: https://github.com/ratatui/awesome-ratatui.

## Base comprobada

Revisión estática del checkout el 2026-10-16; no equivale a validación visual:

- `src/crates/jevalan-tui/Cargo.toml`: Ratatui 0.30, rataflow 0.1 y tachyonfx 0.25.
- `src/crates/jevalan-tui/src/widgets/topology.rs` y `flow_graph.rs`: grafos sobre rataflow.
- `src/crates/jevalan-tui/src/fx.rs`: efectos asociados a eventos y modos off/events/full.
- `src/crates/jevalan-tui/src/widgets/metrics.rs`: resumen, detalle por selección y Sparkline nativa.
- `src/crates/jevalan-tui/src/screens/trace.rs`: camino por nodos y timeline; respuestas y auditorías se convierten a texto. Un árbol exigiría conservar la relación con el evento estructurado, no reconstruir datos desde esas cadenas.
- `src/crates/jevalan-edit/src/inspector.rs`: filas tipadas por campo y estado de edición textual propio.
- `src/crates/jevalan-edit/src/edicion.rs`: borrador y validación local/remota. Las mejoras visuales deben conservar esa autoridad y el guardado por patches.

## Preguntas

1. ¿Puede explicarse una decisión recorriendo nodo, respuesta, señales y regla seleccionada?
2. ¿Qué contenido queda inaccesible con respuestas anidadas o textos largos?
3. ¿Se pueden comparar volumen, errores y latencia de backends sin cambiar continuamente de selección?
4. ¿Qué operaciones de edición faltan realmente para CEL e instructions?
5. ¿Los efectos comunican estado y mantienen legibilidad con tráfico continuo?
6. ¿Qué problemas se resuelven con widgets nativos y helpers existentes?

## Candidatos y prioridad

| Candidato | Hipótesis | Alternativa que debe compararse | Prioridad |
|---|---|---|---|
| tui-tree-widget | Facilita explorar respuestas y señales anidadas | JSON formateado con selección y scroll propios | Alta |
| tui-scrollview | Hace accesible contenido mayor que el panel | Paragraph con scroll y límites explícitos | Alta, condicionada a una carencia |
| ratatui-textarea | Mejora cursor, selección y edición multilinea | Inspector actual | Alta, tras observar la limitación |
| tui-bar-graph | Facilita comparar backends | BarChart y Sparkline nativos | Media |
| tachyonfx existente | Hace reconocibles cambios de estado | Modos actuales y resaltado estático | Media |
| tui-pantry | Aísla estados visuales reproducibles | Ejemplo local con TestBackend y snapshots existentes | Media, herramienta de desarrollo |
| Opaline | Justifica temas configurables | theme.rs compartido | Baja |
| tui-nodes | Resuelve una limitación demostrada de grafos | rataflow actual | Baja, sin sustitución por defecto |

Aplicaciones de referencia: oha para métricas, gitui para foco y acciones contextuales, agx para exploración de trazas. Se estudiarán como productos; no se presupone que su código sea una biblioteca reutilizable.

## Fases

### A. Inventario y referencia

Revisar renderizado, eventos de teclado, estado y tests de las pantallas afectadas. Registrar qué funciona, qué falta y qué sigue sin comprobarse. Usar el grafo MCP para descubrimiento cuando esté disponible; en esta sesión no hay herramientas de ese servidor expuestas.

Preparar datos deterministas: respuesta anidada, cadena larga, auditoría con varias señales, nodo pendiente, error de backend, timeline larga y flujo con instructions multilinea. Verificar primero que el modelo de eventos contiene los datos necesarios. Si no los contiene, registrar la limitación y separar cualquier cambio de protocolo de esta investigación.

Capturar referencia en terminal real a 80x24, 120x40 y 160x50. Usar --fake cuando cubra el escenario; no asumir que reproduce todos los casos.

### B. Viabilidad técnica

Para cada candidato registrar versión exacta y fuente consultada, dependencia Ratatui, MSRV, licencia, dependencias transitivas, actividad de mantenimiento y modelo de foco/estado. La compatibilidad solo se considerará probada después de compilar una prueba con las versiones del proyecto. Comparar siempre con la alternativa existente o nativa.

### C. Pruebas acotadas

Primera prueba: detalle estructurado de un evento seleccionado, con comparación entre árbol y JSON formateado. Mantener la navegación existente del camino/timeline. Medir si permite localizar un valor y explicar la decisión con menos pasos y sin perder contexto.

Segunda prueba, solo si la primera deja una decisión clara: comparativa de backends con barras nativas frente a tui-bar-graph. Mostrar unidad, intervalo, tamaño de muestra y ausencia de datos; no confundir latencia media con percentiles ni acumulados con tasas.

Tercera prueba, condicionada al inventario: edición multilinea aislada. Comprobar Unicode, movimiento de cursor, cancelación, confirmación y entrega del valor al borrador existente. No modificar validación ni persistencia para acomodar el widget.

Cada prueba tendrá una pregunta, baseline, fixture, comando reproducible, capturas y resultado. No crear un framework de demos.

### D. Evaluación y decisión

| Tarea | Evidencia |
|---|---|
| Localizar un valor anidado | Pasos registrados, valor completo y contexto del evento |
| Leer texto largo | Acceso al inicio/final sin truncamiento silencioso |
| Comparar backends | Identificación correcta sobre valores conocidos |
| Editar un campo | Confirmar/cancelar sin alterar otros campos |
| Redimensionar | Foco y selección conservados; sin panic |
| Reconocer un cambio | Estado comprensible con efectos activados y desactivados |

Registrar observaciones del usuario separadas de resultados automáticos. Capturas estáticas no prueban navegación ni animaciones. No fijar mejoras porcentuales sin medir baseline y candidato sobre la misma tarea.

## Condiciones de aceptación

- Mejora observable de una tarea concreta frente a la referencia.
- Compilación con stack compatible y una prueba pequeña de nueva lógica no trivial.
- Navegación por teclado, foco visible y estado distinguible sin depender solo del color.
- Contenido accesible, incluidos Unicode, valores vacíos y estructuras profundas.
- Resize y modos de efectos existentes preservados.
- Validación, borrador y guardado por patches conservados.
- Coste justificado frente a reutilizar Ratatui y dependencias instaladas.

## Límites operativos

No modificar config/flows/tool-risk-local.yaml ni config/signals/. Las pruebas de edición usarán copias temporales. Sin proveedores de pago, tráfico real, cambios de daemon ni publicación. No instalar dependencias ni integrar prototipos como parte de la fase documental. Una prueba ejecutable posterior debe respetar los permisos del entorno y el alcance autorizado.

Al ejecutar tests en Windows, comprobar TEMP/TMP y usar un directorio escribible. No atribuir fallos de permisos al candidato. Mantener artefactos y capturas fuera de los flujos operativos.

## Entregables y cierre

1. Inventario con rutas del código y limitaciones observadas.
2. Matriz de versiones, compatibilidad, licencia, mantenimiento y coste.
3. Pruebas seleccionadas con fixtures, comandos y capturas nombradas.
4. Decisión por candidato con evidencia y límites de verificación.
5. Propuesta del primer cambio de producto: archivos afectados, comportamiento, validación y retirada.

Cerrar cuando se pueda recomendar una primera mejora o demostrar que lo existente basta. Aplazar candidatos sin problema concreto. Fuera de alcance: web UI, migración de framework, sustitución general de rataflow y efectos decorativos.

## Estado de ejecución

- [x] Revisar dependencias y puntos de integración iniciales.
- [ ] Completar inventario de renderizado, teclado y tests.
- [ ] Capturar baseline en terminal real.
- [ ] Verificar versiones y licencias de candidatos prioritarios.
- [ ] Ejecutar primera prueba aislada y decidir.

No hay prototipos compilados ni validación visual realizada.
