Actúa como un Arquitecto de Software Principal especializado en Node.js/TypeScript, WebSockets y diseño de agentes de IA.

Quiero iniciar un nuevo proyecto llamado "jevalon". El objetivo es crear un proxy/gateway daemon local hiperligero que actúe como un Hub Unificado de Decisiones para herramientas CLI (como Crush/Charmbracelet), extensiones de VS Code y una interfaz gráfica (GUI) en tiempo real.

Diseña la estructura base del proyecto con el siguiente alcance y arquitectura:

1. SERVIDOR PROXY LOCAL (Fastify o Express + WebSockets aunque tiraria por go que opinas?):
   - Expón un puerto local (ej. 8080).
   - Implementa un endpoint compatible con `/v1/chat/completions` y un endpoint `/v1/decide` para interceptar llamadas de clientes como Crush o scripts CLI.
   - Crea un canal WebSocket/SSE (`ws://localhost:8080/events`) para emitir telemetría de eventos en tiempo real cuando se tome una decisión o se ejecute un hook.

2. ORQUESTACIÓN Y LÓGICA (Simulación/Estructura base de Laya + JEV):
   - Diseña un pipeline extensible con middlewares que simulen la ejecución de hooks:
     * Pre-run / Safety (ej: `is-malicious`)
     * Skill Router (ej: `jev-skill-router` para derivar tareas a herramientas específicas)
     * Validation / Stop hook (ej: `jev-belay`)
   - Cada paso del pipeline debe estructurarse con esquemas/contratos de tipo estricto (TypeScript interfaces) para asegurar entradas/salidas deterministas.

3. ESTADO Y EVENTOS:
   - Implementa un EventBus interno simple.
   - Cuando se ejecute una petición, el EventBus debe notificar los estados: `HOOK_START`, `ROUTED`, `CONFIDENCE_SCORE`, `HOOK_END` a todos los clientes WebSocket conectados.

4. ESTRUCTURA DE ARCHIVOS INICIAL:
   - Genera una arquitectura de carpetas modular limpia (`/src/server`, `/src/pipeline`, `/src/hooks`, `/src/types`).
   - Proporciona un script `index.ts` inicial funcional que levante el servidor, junto con un pequeño script ejecutable CLI de prueba para enviar una petición al proxy y ver cómo el evento se emite por el canal de telemetría.

Comienza generando la estructura de archivos recomendada, el `package.json` con las dependencias clave y el código del servidor proxy base.