## Context

El repositorio aún no tiene código. Decisiones de partida, confirmadas por el usuario el 24-12-2026: Tauri 2, Rust y Svelte 5, con las CLI instaladas como agentes. Se descartó Electron porque obligaría a reescribir módulos reutilizables de [Ariadna](https://github.com/jamartif/Ariadna), un cliente Git del mismo autor hecho con Tauri.

Salidas comprobadas en macOS el 24-12-2026, con un entorno mínimo:

| CLI | Versión | Sesión |
|---|---|---|
| Claude | `claude --version` → stdout `2.1.352 (Claude Code)` | `claude auth status` → JSON en stdout con `loggedIn`. Sin sesión: `loggedIn: false` y código 1. Incluye correo y organización. |
| Codex | `codex --version` → stdout `codex-cli 0.179.0` | `codex login status` → **stderr** `Logged in using ChatGPT`, código 0. Sin sesión: `Not logged in`, código 1. Puede haber avisos antes. |
| Copilot | `copilot --version` → stdout `GitHub Copilot CLI 1.0.129.` y una segunda línea | No existe consulta de sesión |
| OpenCode | `opencode --version` → stdout `opencode v2.6.7` | `opencode auth list --format json` → lista JSON en stdout: `[{ id, name, connections: [{ type, id, label, method }] }]`. En una prueba con una carpeta personal vacía no terminó en 20 s. |

## Goals / Non-Goals

**Goals:** base mínima del proyecto y detección comprobable sin las CLI reales.

**Non-Goals:** interfaz genérica para lanzar trabajos con los agentes; llegará en el cambio siguiente.

## Decisions

### Estructura

```text
Cargo.toml            workspace: crates/agents (tarea 1.1) y src-tauri (se añade en la 3.1)
package.json          solo la CLI de Tauri (tarea 3.1)
crates/agents/        harness-agents: detección, sin dependencia de Tauri
src-tauri/            harness-app: ventana y comando detect_agents
ui/                   Svelte 5 + TypeScript + Vite
```

### Contrato entre Rust y la interfaz

El comando `detect_agents`, sin argumentos, devuelve siempre que termina bien cuatro elementos en este orden: `claude`, `codex`, `copilot`, `opencode`.

```ts
type AgentReport = {
  id: 'claude' | 'codex' | 'copilot' | 'opencode';
  name: string;            // 'Claude', 'Codex', 'GitHub Copilot', 'OpenCode'
  installed: boolean;
  path: string | null;     // null si no está instalado
  version: string | null;  // solo el número, p. ej. '0.179.0'
  session: 'signedIn' | 'signedOut' | 'unknown';
  problem: 'timeout' | 'failed' | 'unrecognizedOutput' | null;
};
```

Un agente no instalado tiene `path` y `version` a `null`, `session: 'unknown'` y `problem: null`.

La llamada puede rechazarse si falla el propio comando. La interfaz muestra entonces un texto fijo, nunca el error recibido.

### API de `harness-agents`

- `SearchDirs::from_parts(path: Option<&OsStr>, home: Option<&Path>)` es una función pura que construye las carpetas en el orden de la especificación, sin duplicados. `SearchDirs::from_system()` la llama con el entorno real. `SearchDirs::new(Vec<PathBuf>)` permite inyectarlas en tests.
- `locate(program: &str, dirs: &SearchDirs) -> Option<PathBuf>` devuelve el primer archivo normal con algún bit de ejecución; sigue enlaces simbólicos.
- `detect_all(dirs: &SearchDirs, timeout: Duration) -> Vec<AgentReport>` es asíncrona, consulta los cuatro agentes en paralelo y conserva el orden.

Las consultas de versión y sesión de un agente también van en paralelo, así que el total ronda un solo `timeout`. La app usa 10 segundos; los tests, 2.

### Reglas de interpretación

- **Versión:** primera coincidencia en stdout de `\d{1,6}\.\d{1,6}\.\d{1,6}(?:-[0-9A-Za-z]{1,16}(?:\.[0-9A-Za-z]{1,16}){0,3})?`. Código distinto de 0 → `failed`. Código 0 sin versión → `unrecognizedOutput`.
- **Claude:** se lee solo `loggedIn` (booleano) del JSON de stdout, sea cual sea el código de salida. Si no se puede leer: código 0 → `unknown` con `unrecognizedOutput`; otro código → `unknown` con `failed`.
- **Codex:** se juntan stdout y stderr y se mira línea a línea, sin espacios al principio ni al final; decide la primera que coincida. Empieza por `Not logged in` → `signedOut`; empieza por `Logged in` → `signedIn`. Si no hay ninguna: código 0 → `unknown` con `unrecognizedOutput`; otro código → `unknown` con `failed`.
- **Copilot:** no se consulta; `unknown` sin problema.
- **OpenCode:** se suman los elementos de `connections` de toda la lista. Código 0 con uno o más → `signedIn`; código 0 con ninguno, incluida la lista vacía → `unknown` sin problema, porque OpenCode puede usar credenciales que no lista; código distinto de 0 → `unknown` con `failed`; JSON no reconocido → `unknown` con `unrecognizedOutput`.
- Un proceso que no se puede lanzar o que muere por una señal se trata como código distinto de 0.
- Una consulta agotada produce `timeout`. Si fallan versión y sesión, se conserva el problema de la versión.
- La versión y la sesión son consultas independientes: el fallo de una no evita la otra.

### Lanzar procesos con `ariadna-process`

Dependencia git fijada a `f08b4eb77a9a0bbcead4b472d368ad9fc132c543`. Su URL es `https://github.com/jamartif/Ariadna`. Aporta tiempo máximo, cierre del grupo de procesos y entorno por lista blanca.

Su tiempo máximo solo cubre la espera del proceso: después lee la salida hasta el final, y un proceso hijo que la retenga puede bloquearlo. Por eso cada llamada a `run` se envuelve en `tokio::time::timeout(timeout + 1 s)`, y si vence se devuelve `timeout`.

**Entorno.** Se usa `EnvPolicy::AllowlistSecretFiltered` con:

- permitidas: `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_*`, `TMPDIR`, `SHELL`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `XDG_STATE_HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` y `COPILOT_HOME`;
- excluidas si contienen: `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD` o `API_KEY`.

`PATH` se fija con `.env()` a las carpetas de búsqueda unidas, porque una CLI puede necesitar otros programas.

Alternativa descartada: `tokio::process` directo; obligaría a reescribir el cierre del árbol de procesos.

### Buscar en carpetas conocidas

Alternativas descartadas: leer el PATH del shell de inicio, porque ejecuta los archivos de configuración del usuario y puede tardar o bloquearse; y pedir la ruta a mano, porque complica el primer uso. Si una CLI no aparece, la interfaz dice «No encontrado», no «no instalado».

### Privacidad por construcción

`AgentReport` no tiene ningún campo de texto libre procedente de una CLI: la versión pasa por la expresión regular y el resto son enumerados. Los errores se reducen a `problem` y no se registra la salida.

### Interfaz

Un componente `AgentPanel.svelte` llama a `detectAgents()` de `ui/src/lib/api.ts`, único punto que usa `invoke`. El estado se expresa con texto, no solo con color. Tema claro y oscuro según el sistema, sin librería de componentes.

| Situación | Texto exacto |
|---|---|
| Título | `Agentes` |
| Comprobación en curso | `Comprobando agentes…` (en un elemento con `role="status"`) |
| Botón | `Volver a comprobar` |
| `installed: false` | `No encontrado` |
| Versión presente / ausente | `Versión 0.179.0` / `Versión desconocida` |
| `signedIn` / `signedOut` / `unknown` | `Sesión iniciada` / `Sesión no iniciada` / `Sesión desconocida` |
| `timeout` | `La consulta tardó demasiado` |
| `failed` | `La consulta falló` |
| `unrecognizedOutput` | `Respuesta no reconocida` |
| Error completo | `No se pudieron comprobar los agentes. Inténtalo de nuevo.` (en un elemento con `role="alert"`) |

Si está instalado se muestran nombre, ruta, versión, sesión y aviso, si lo hay. Si no, solo nombre y `No encontrado`. Durante una repetición y tras un error se conservan los resultados anteriores; el error desaparece al empezar otra comprobación.

### Herramientas

- **Rust:** canal `stable` con `clippy` y `rustfmt`, edición 2021, `max_width = 100`. Dependencias: `serde` (derive), `serde_json`, `regex`, `tokio` (`macros`, `rt-multi-thread`, `time`), `futures`; en tests, `tempfile`.
- **Interfaz:** todo dentro de `ui/`, Node 22.12 o posterior, versiones exactas: `svelte` 5.57.3, `@sveltejs/vite-plugin-svelte` 7.3.1, `vite` 8.3.7, `vitest` 5.1.0, `svelte-check` 4.7.8, `typescript` 5.9.3, `jsdom` 26.1.0, `@testing-library/svelte` 5.4.2, `@testing-library/jest-dom` 7.0.1, `@testing-library/user-event` 14.6.8, `@types/node` 22.20.5 y `@tauri-apps/api` 2.12.4. Son las que ya usa Ariadna juntas.
- **Tauri:** `tauri` y `tauri-build` 2. `package.json` en la raíz, privado, con `@tauri-apps/cli` 2.13.1 y el script `tauri`; se ejecuta desde la raíz.

### Configuración de Tauri

- `productName`: `Harness OpenSpec`; `identifier`: `es.javiermartinez.harness-openspec`; versión `0.1.0`.
- Ventana `main`: título `Harness OpenSpec`, 960 × 680, mínimo 640 × 480.
- `frontendDist`: `../ui/dist`; `devUrl`: `http://localhost:5183`; `beforeDevCommand` y `beforeBuildCommand` ejecutan `npm run dev` y `npm run build` en `../ui`.
- CSP: `default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src ipc: http://ipc.localhost`.
- `capabilities/default.json`: ventana `main`, único permiso `core:default`. Sin plugins.
- Paquete: destino `app`; iconos generados con `npm run tauri icon assets/icon.svg`, conservando solo los de macOS y los PNG que use la configuración.
- `detect_agents` llama a `SearchDirs::from_system()` en cada invocación.
- Tauri lee `ui/dist` al compilar, así que la interfaz se construye antes que `src-tauri`, también en la integración continua.

### Pruebas sin CLI reales

Los tests de Rust crean ejecutables falsos (`#!/bin/sh`) en una carpeta temporal. Los de la interfaz sustituyen `detectAgents`. Así la integración continua no necesita cuentas.

## Risks / Trade-offs

- [Una CLI cambia el texto de su respuesta] → el resultado es `unknown` con aviso, nunca una afirmación falsa.
- [El usuario se identifica con una clave en una variable de entorno, que la app filtra] → `signedOut` significa «sin sesión guardada visible para la app». Se revisará al lanzar trabajos con cada CLI.
- [OpenCode puede bloquearse en su primer uso, sin configuración previa] → el usuario vería `La consulta tardó demasiado`; no se afirma nada falso y el resto funciona.
- [La dependencia de Ariadna queda atrás] → se actualiza a mano, cambiando el commit.
- [Una CLI instalada con un gestor de versiones de Node queda fuera de las carpetas conocidas] → aparece como «No encontrado»; se añadirá su carpeta si ocurre.
