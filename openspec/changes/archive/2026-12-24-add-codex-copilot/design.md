# Diseño

Todo lo que sigue se comprobó en este Mac el 24-12-2026 con Codex 0.179.0 y Copilot 1.0.129.

## 1. Elección de CLI

`ExecCli` pasa a `Claude, Codex, Copilot, OpenCode`, en ese orden en todas partes (enumeración, `list_models`, desplegable). En JSON y en `cli:modelo`: `claude`, `codex`, `copilot`, `opencode`. Los valores por defecto de los proyectos no cambian.

Las dos nuevas reciben el esquema en el texto de la petición, como OpenCode, y su respuesta se interpreta igual: `build_prompt` y la extracción del JSON de `exec/opencode.rs` pasan a un módulo común `exec/schema.rs`. No se usa `--output-schema` de Codex: exige un subconjunto de JSON Schema que los nuestros no cumplen.

La petición va por la entrada estándar.

## 2. Codex (`exec/codex.rs`)

El programa se lanza por su ruta canónica (`fs::canonicalize`): por el enlace de Homebrew, su ayudante para editar no arranca dentro del sandbox. `D` es esa misma ruta: basta con el ejecutable, y así no se abre ninguna carpeta. Si el archivo termina en `.js` (instalación con npm), `D` es la carpeta superior a la que lo contiene.

```
exec --json --ephemeral --ignore-user-config --ignore-rules --skip-git-repo-check --strict-config
-m <modelo>
-c default_permissions="harness"
-c permissions.harness.filesystem={":minimal"="read",":slash_tmp"="deny",":tmpdir"="write","<D>"="read",":project_roots"={"."="<read|write>","**/.env"="deny","**/.env.*"="deny"}}
-c permissions.harness.network.enabled=false
-c approval_policy="never"
-c project_doc_max_bytes=0
-c skills.include_instructions=false
-c web_search="disabled"
--disable <cada una de: apps plugins hooks multi_agent browser_use computer_use image_generation goals>
-
```

`"."` vale `read` con `Access::ReadOnly` y `write` con `Access::EditFiles`. Las rutas se escriben como cadena JSON, que también es una cadena TOML válida.

Entorno: `filtered_env` con `TMPDIR` sustituido por una carpeta temporal propia de la llamada, que se borra al terminar. Es la única carpeta temporal que ve: sin ese cambio, `:tmpdir` daría acceso a la del usuario. `CODEX_HOME` es otra carpeta temporal por llamada, que solo contiene un enlace `auth.json` a la sesión del usuario (la de su `CODEX_HOME`, leída del entorno de la app, o `~/.codex`). Con la carpeta real, Codex añade el `AGENTS.md` global del usuario aunque se use `--ignore-user-config`. Al renovar la sesión escribe a través del enlace, así que la del usuario se conserva. Si no existe `auth.json`, no se enlaza nada y Codex explica que no hay sesión. Ninguna de las dos carpetas está dentro de la otra y el sandbox no da acceso a `CODEX_HOME`.

Con esto, comprobado: lee y busca en la copia; no lee `.env`, la carpeta del usuario, `/tmp`, otras carpetas temporales ni sus credenciales; no tiene red; en solo lectura no escribe. Sí puede leer archivos del sistema y nombres de aplicaciones.

Salida, un objeto JSON por línea; las que no lo son se ignoran. El orden de decisión está en la sección 4.

- `item.completed` con `item.type == "agent_message"`: el texto de la respuesta es el del último.
- `turn.completed`: `usage.input_tokens` y `usage.output_tokens`. Sin coste.
- `error` y `turn.failed` (`message` o `error.message`): fallo. Es `ModelUnavailable` si el mensaje, sin distinguir mayúsculas, contiene «model» y además «not supported», «does not exist», «not found» o «not available»; si no, `Failed`.
- Un `item` de tipo `error` es un aviso y no hace fallar la llamada.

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

Entorno: `filtered_env` más `COPILOT_HOME`, una carpeta temporal por llamada: evita los *hooks*, extensiones y servidores del usuario y no deja sesiones guardadas. Solo contiene un `config.json` con `loggedInUsers` y `lastLoggedInUser` (de cada cuenta, `host`, `login` y `kind`), tomados de la carpeta del usuario (su `COPILOT_HOME` o `~/.copilot`; el archivo empieza con líneas `//`). La credencial sigue en el llavero de macOS y no se copia ningún otro campo. Sin esos datos, Copilot recurre a la sesión de `gh`, que puede faltar o ser otra cuenta, y no declara sus modelos. Si no se pueden leer, la carpeta queda vacía. `usage.json` va en otra carpeta temporal.

Comprobado: lee, busca y edita en la copia; un archivo de fuera, también a través de un enlace simbólico, se deniega; no hay terminal ni red.

Salida, un objeto JSON por línea:

- `assistant.message`: la respuesta es el último `data.content` no vacío, y `data.model` es el modelo que respondió.
- `session.error`: fallo con `data.message`; `ModelUnavailable` con la misma regla que Codex (función común).
- `result`: `exitCode`.
- Tokens: suma de `modelMetrics.*.usage.inputTokens` y `outputTokens` de `usage.json`. Si falta o no se lee, desconocidos. Sin coste.

## 4. Qué manda en la salida

Para las dos CLI, en este orden, con un test por fila y `with_truncated` en los mensajes:

1. `turn.failed` o `session.error`: fallo (`ModelUnavailable` o `Failed`).
2. Un `error` de Codex sin un `turn.completed` posterior: igual.
3. Código del proceso, o `exitCode` de `result`, distinto de 0: `Failed` con el final de la salida de error.
4. Falta `turn.completed` (Codex) o `result` (Copilot): `InvalidReply`. Una respuesta parcial nunca se da por buena.
5. Sin texto o en blanco: `Failed`, como en OpenCode.
6. Con esquema y sin JSON legible: `InvalidReply`.

## 5. Modelo que respondió

`Usage` gana `model: Option<String>` con `#[serde(default)]`. Solo lo rellena Copilot, y solo si es distinto del pedido. En la tabla de uso se ve «auto (gpt-6-luna)». En JSON, `usage.model` es una cadena o `null`, siempre presente al escribir. Las ejecuciones guardadas sin el campo se siguen leyendo.

## 6. Modelos disponibles (`models.rs`)

- **Codex:** `codex debug models` (ruta canónica, sin entrada, con el mismo `CODEX_HOME` temporal). Un JSON con `models[]`; se toman los de `visibility == "list"`, `id` = `slug`, `name` = `display_name` o `slug`, en su orden.
- **Copilot:** `copilot --acp --no-auto-update --disable-builtin-mcps --no-custom-instructions`, con el mismo `COPILOT_HOME` temporal. Entrada: dos líneas JSON-RPC, `initialize` (`{"protocolVersion":1,"clientCapabilities":{}}`, id 1) y `session/new` (`{"cwd":<carpeta temporal>,"mcpServers":[]}`, id 2). La respuesta con `id` 2 trae `result.models.availableModels[]` (`modelId`, `name`) o, si falta, `result.configOptions[]` con `id == "model"` y `options[]` (`value`, `name`). Los repetidos se quitan. `error` en esa respuesta es `Failed`. Con la cuenta probada solo ofrece `auto`.

El servidor de Copilot termina si se cierra su entrada y no termina solo si se deja abierta. `crates/runner` añade `run_until(spec, cancel, done: impl Fn(&[u8]) -> bool + Send)`: igual que `run`, pero mantiene abierta la entrada y, en cuanto una línea completa de la salida cumple `done`, termina el grupo de procesos y devuelve `Ending::Stopped` con la salida leída. `run` no cambia de comportamiento ni `ProcessSpec` de forma. Donde se usa `run`, `Stopped` es imposible y se trata como error, nunca como éxito (`crates/workspace/src/git.rs`, `crates/core/src/openspec.rs`, `exec/mod.rs`). Si el proceso termina solo antes de cumplir `done`, `Ending::Exited`.

Para Copilot, `done` acepta solo un objeto con `id` igual a 2 y `result` o `error`. Con `Stopped` o código 0 se interpreta la salida; si no contiene esa respuesta, `Failed`.

## 7. Copia de trabajo (`crates/workspace/src/shield.rs`)

Además de lo actual, se retiran mientras trabaja un agente, y no puede crearlos ni cambiarlos el implementador: las carpetas `.codex`, `.copilot` y `.agents`; dentro de `.github`, `hooks`, `copilot`, `extensions`, `agents`, `skills` y `mcp.json`; y dentro de `.claude`, `settings.json`, `settings.local.json`, `agents`, `skills` y `hooks` (Copilot también los lee). Mismas reglas que `.opencode`: sin distinguir mayúsculas, en cualquier nivel salvo `node_modules`, y se restauran al terminar. El resto de `.github` (por ejemplo, `workflows`) y de `.claude` no se toca.

Un enlace simbólico llamado `.github` o `.claude` se retira siempre, aunque apunte dentro de la copia: si no, sus archivos se verían con esa ruta. Todo se decide con una única función sobre la ruta relativa completa, que comparten la retirada, la comprobación de destinos de enlaces y el saneado posterior. Tests: `.github -> gh`, `.GitHub/Hooks`, `sub/.github/mcp.json` y que `.github/workflows` se puede leer y cambiar.

## 8. Interfaz

`ExecCli` en `api.ts`, la validación de `config.ts` y `ALL_CLIS` admiten las cuatro. Un único mapa de nombres, `CLI_NAMES` en `api.ts` («Claude», «Codex», «GitHub Copilot», «OpenCode»), que usan `ModelFields`, `RunView` (en lugar de su mapa propio) y la tabla de uso de `DeliveredSummary`. Las opciones del desplegable de CLI salen de él. La lista de Codex y Copilot se muestra como la de Claude. Una CLI no instalada se puede elegir, y su motivo se ve como ahora. En `api.ts`, `Usage` gana `model?: string | null`; la tabla muestra «pedido (respondido)» solo si es una cadena no vacía.

`loadModels` da por resuelta una CLI con `problem` `notInstalled`: sin eso, a quien le falte una se le repetirían todas las consultas al abrir cada pantalla. «Volver a buscar» sigue forzándolas.

## Riesgos

- **Codex usa comandos.** Los limita el sandbox de macOS que aplica el propio Codex, no la app. `--strict-config` hace fallar la llamada si una versión futura deja de reconocer una clave, en vez de trabajar sin límites. El test con CLI reales lo comprueba y hay que repetirlo al actualizar.
- **Un nombre de `--disable` desaparece en otra versión.** Codex fallaría con un mensaje claro y la ejecución pasaría a «Necesita tu ayuda».
