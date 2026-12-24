# Diseño

Todo lo que sigue se comprobó en este Mac el 24-12-2026 con Codex 0.179.0 y Copilot 1.0.129.

## 1. Elección de CLI

`ExecCli` pasa a `Claude, Codex, Copilot, OpenCode`, en ese orden en todas partes (enumeración, `list_models`, desplegable). En JSON y en `cli:modelo`: `claude`, `codex`, `copilot`, `opencode`. Los valores por defecto de los proyectos no cambian.

Las dos nuevas reciben el esquema en el texto de la petición, como OpenCode, y su respuesta se interpreta igual: `build_prompt` y la extracción del JSON de `exec/opencode.rs` pasan a un módulo común `exec/schema.rs`. No se usa `--output-schema` de Codex: exige un subconjunto de JSON Schema que los nuestros no cumplen.

La petición va por la entrada estándar.

## 2. Codex (`exec/codex.rs`)

El programa se lanza por su ruta canónica (`fs::canonicalize`): por el enlace de Homebrew, su ayudante para editar no arranca dentro del sandbox. `D` es la carpeta de esa ruta canónica o, si el archivo termina en `.js`, la carpeta superior a ella.

```
exec --json --ephemeral --ignore-user-config --ignore-rules --skip-git-repo-check --strict-config
-m <modelo>
-c default_permissions="harness"
-c permissions.harness.filesystem={":minimal"="read",":slash_tmp"="deny",":tmpdir"="write","<D>"="read",":project_roots"={"."="<read|write>","**/.env"="deny","**/.env.*"="deny"}}
-c permissions.harness.network.enabled=false
-c approval_policy="never"
-c project_doc_max_bytes=0
-c web_search="disabled"
--disable <cada una de: apps plugins hooks multi_agent browser_use computer_use image_generation goals>
-
```

`"."` vale `read` con `Access::ReadOnly` y `write` con `Access::EditFiles`. Las rutas se escriben como cadena JSON, que también es una cadena TOML válida.

Entorno: `filtered_env` con `TMPDIR` sustituido por una carpeta temporal propia de la llamada, que se borra al terminar. Es la única carpeta temporal que ve: sin ese cambio, `:tmpdir` daría acceso a la del usuario. `CODEX_HOME` se añade a las variables permitidas de `filtered_env`: ahí está la sesión; el sandbox impide que los comandos la lean.

Con esto, comprobado: lee y busca en la copia; no lee `.env`, la carpeta del usuario, `/tmp`, otras carpetas temporales ni sus credenciales; no tiene red; en solo lectura no escribe. Sí puede leer archivos del sistema y nombres de aplicaciones.

Salida, un objeto JSON por línea; las que no lo son se ignoran:

- `item.completed` con `item.type == "agent_message"`: el texto de la respuesta es el del último.
- `turn.completed`: `usage.input_tokens` y `usage.output_tokens`. Sin coste.
- `error` y `turn.failed` (`message` o `error.message`): fallo. Es `ModelUnavailable` si el mensaje, sin distinguir mayúsculas, contiene «model» y además «not supported», «does not exist», «not found» o «not available»; si no, `Failed`.
- Un `item` de tipo `error` es un aviso y no hace fallar la llamada.
- Sin `turn.completed` ni error: `InvalidReply` si el código es 0; si no, `Failed` con el final de la salida de error.

## 3. Copilot (`exec/copilot.rs`)

```
--model <modelo> --output-format json --stream off --no-color --log-level none
--no-auto-update --no-custom-instructions --disable-builtin-mcps --no-ask-user --disallow-temp-dir
--usage-output-file <carpeta temporal>/usage.json
--available-tools view grep rg glob [edit create apply_patch]
[--allow-tool write]
--deny-tool shell [write] read(.env) read(.env.*) write(.env) write(.env.*)
```

Con `Access::EditFiles` se añaden las tres herramientas de edición y `--allow-tool write`. Con `ReadOnly`, `write` va en `--deny-tool`. `apply_patch` es la herramienta de edición de los modelos GPT.

Entorno: `filtered_env` más `COPILOT_HOME`, una carpeta temporal vacía por llamada: evita los *hooks*, extensiones y servidores del usuario y no deja sesiones guardadas. La sesión iniciada está en el llavero de macOS y sigue funcionando. `usage.json` va en otra carpeta temporal.

Comprobado: lee, busca y edita en la copia; un archivo de fuera, también a través de un enlace simbólico, se deniega; no hay terminal ni red.

Salida, un objeto JSON por línea:

- `assistant.message`: la respuesta es el último `data.content` no vacío, y `data.model` es el modelo que respondió.
- `session.error`: fallo con `data.message`; `ModelUnavailable` con la misma regla que Codex (función común).
- `result`: `exitCode` distinto de 0 es fallo.
- Tokens: suma de `modelMetrics.*.usage.inputTokens` y `outputTokens` de `usage.json`. Si falta o no se lee, desconocidos. Sin coste.

## 4. Modelo que respondió

`Usage` gana `model: Option<String>` con `#[serde(default)]`. Solo lo rellena Copilot, y solo si es distinto del pedido. En la tabla de uso se ve «auto (gpt-6-luna)». Las ejecuciones guardadas sin el campo se siguen leyendo.

## 5. Modelos disponibles (`models.rs`)

- **Codex:** `codex debug models` (ruta canónica, sin entrada). Un JSON con `models[]`; se toman los de `visibility == "list"`, `id` = `slug`, `name` = `display_name` o `slug`, en su orden.
- **Copilot:** `copilot --acp --no-auto-update --disable-builtin-mcps --no-custom-instructions`, con `COPILOT_HOME` temporal. Entrada: dos líneas JSON-RPC, `initialize` (`{"protocolVersion":1,"clientCapabilities":{}}`, id 1) y `session/new` (`{"cwd":<carpeta temporal>,"mcpServers":[]}`, id 2). La respuesta con `id` 2 trae `result.models.availableModels[]` (`modelId`, `name`) o, si falta, `result.configOptions[]` con `id == "model"` y `options[]` (`value`, `name`). Los repetidos se quitan. `error` en esa respuesta es `Failed`. Con la cuenta probada solo ofrece `auto`.

El servidor de Copilot termina si se cierra su entrada y no termina solo si se deja abierta. `crates/runner` añade `run_until(spec, cancel, done: impl Fn(&[u8]) -> bool + Send)`: igual que `run`, pero mantiene abierta la entrada y, en cuanto una línea completa de la salida cumple `done`, termina el grupo de procesos y devuelve `Ending::Stopped` con la salida leída. `run` no cambia de comportamiento ni `ProcessSpec` de forma.

## 6. Copia de trabajo (`crates/workspace/src/shield.rs`)

Además de lo actual, se retiran mientras trabaja un agente, y no puede crearlos ni cambiarlos el implementador: las carpetas `.codex` y `.copilot`, y dentro de `.github`, `hooks`, `copilot` y `mcp.json`. Mismas reglas que `.opencode`: sin distinguir mayúsculas, en cualquier nivel salvo `node_modules`, y se restauran al terminar. El resto de `.github` (por ejemplo, `workflows`) no se toca.

## 7. Interfaz

`ExecCli` en `api.ts`, la validación de `config.ts` y `ALL_CLIS` admiten las cuatro. Un único mapa de nombres, `CLI_NAMES` en `api.ts` («Claude», «Codex», «GitHub Copilot», «OpenCode»), que usan `ModelFields` y `RunView`. Las opciones del desplegable de CLI salen de él. La lista de Codex y Copilot se muestra como la de Claude. Una CLI no instalada se puede elegir, y su motivo se ve como ahora. La tabla de uso muestra `usage.model` cuando existe.

## Riesgos

- **Codex usa comandos.** Los limita el sandbox de macOS que aplica el propio Codex, no la app. `--strict-config` hace fallar la llamada si una versión futura deja de reconocer una clave, en vez de trabajar sin límites. El test con CLI reales lo comprueba y hay que repetirlo al actualizar.
- **Un nombre de `--disable` desaparece en otra versión.** Codex fallaría con un mensaje claro y la ejecución pasaría a «Necesita tu ayuda».
