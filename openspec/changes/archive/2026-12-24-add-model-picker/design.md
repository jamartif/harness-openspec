# Diseño

## 1. Detección (`crates/agents/src/models.rs`)

```rust
#[serde(rename_all = "camelCase")]
pub struct ModelOption { pub id: String, pub name: String }
#[serde(rename_all = "camelCase")]
pub struct CliModels { pub cli: ExecCli, pub models: Vec<ModelOption>, pub problem: Option<ModelsProblem> }
#[serde(rename_all = "camelCase")]
pub enum ModelsProblem { NotInstalled, Timeout, Failed }

pub async fn list_models(dirs: &SearchDirs, timeout: Duration) -> Vec<CliModels>
```

Devuelve siempre una entrada por cada `ExecCli`, en el orden Claude, OpenCode, consultadas a la vez. `models` va vacío si y solo si hay `problem`.

La consulta usa el mismo ejecutable que hará el trabajo (`locate` con las mismas carpetas) y el entorno equivalente: puede haber dos versiones instaladas con listas distintas, y la configuración personal del usuario no se aplica al trabajar. Se lanza con `harness_runner::run` (no con `ariadna_process`), `filtered_env`, una carpeta temporal vacía como directorio de trabajo, `proc_dir: None` y 1 MiB de salida máxima. Para no duplicar código, en `exec/mod.rs` pasan a `pub(crate)` el módulo `opencode`, `ExecCli::program` y `join_search_path`.

- **Claude.** Argumentos: `-p --input-format stream-json --output-format stream-json --verbose --setting-sources "" --strict-mcp-config --disable-slash-commands --no-session-persistence`. Entrada estándar: una línea `{"type":"control_request","request_id":"models","request":{"subtype":"initialize"}}` y fin. No envía ningún mensaje al modelo. Se busca en la salida, línea a línea, la primera con `type` `control_response` (puede haber otras antes y líneas que no son JSON) y se lee `response.response.models[]`: `value`, `resolvedModel`, `displayName`. `id` = `resolvedModel` si existe y, si no, `value`; `name` = `displayName` o, si falta, `id`. `value == "default"` se omite siempre si no trae `resolvedModel`; si lo trae, solo se incluye cuando ese `id` no aparece en otra entrada, con `name` = `id`. Se guarda el identificador resuelto y no el alias: así una actualización de la CLI no cambia el modelo de un proyecto sin avisar.
- **OpenCode.** `models --standalone`, con el mismo `XDG_CONFIG_HOME` temporal y vacío y las mismas variables que `exec/opencode.rs` (`build_env` con acceso de solo lectura) y sin entrada estándar. Un modelo por línea; se aceptan solo las que tienen la forma `proveedor/modelo`, sin espacios. `id` y `name` son la línea completa.
- En los dos: se conserva el orden de la CLI, sin identificadores repetidos (gana el primero), vacíos ni que empiecen por `-`.
- Problemas: no localizada, `NotInstalled`; sin tiempo, `Timeout`; error al preparar la carpeta temporal o el PATH, error al lanzar, código distinto de 0, respuesta ilegible o sin modelos, `Failed`.
- La respuesta de Claude contiene datos de la cuenta: no se registra, ni se devuelve, ni aparece en ningún error.

Comando de Tauri `list_models`, junto a `detect_agents` en `main.rs`, con 15 s de límite. No recibe nada y no falla.

## 2. Interfaz

`api.ts`: tipos `ModelOption`, `CliModels`, `ModelsProblem` (`'notInstalled' | 'timeout' | 'failed'`) y `listModels()`.

`lib/models.svelte.ts`: estado compartido `{ loading: boolean; commandFailed: boolean; clis: CliModels[] }` con `loadModels()` (no repite la consulta si está en curso o ya terminó bien en todas las CLI) y `reloadModels()`. `commandFailed` pasa a `true` si falla el comando y solo vuelve a `false` cuando una consulta termina bien. Durante una recarga, o si falla, se conserva `clis`; y si una CLI que tenía modelos vuelve con `problem`, se conservan los que tenía. Una función lo reinicia en los tests.

Para cada CLI, en este orden: con modelos, desplegable; con `problem`, o sin entrada y con `commandFailed`, campo de texto; en otro caso, cargando.

`lib/ModelFields.svelte`: los dos campos de una función, que sustituyen a los de `ProjectSettings` y `HelpDecision`.

Propiedades: `role` (`redactar`, `revisar`, `implementar`), `choice: ModelChoice`, `error?: string`, `errorId?: string`, `cliId`, `modelId`, `hideLabels?: boolean`, `disabled?: boolean`, `onChange: (choice: ModelChoice) => void`. Conserva los identificadores, etiquetas y atributos de error que ya usan las dos pantallas («CLI para redactar», «Modelo para redactar»). `ProjectSettings` pasa `hideLabels` (clase `visually-hidden`); `HelpDecision` no. Pinta el error dentro del `.field` del modelo, con `errorId`, y las dos pantallas eliminan el suyo. Incluye su rejilla `minmax(0, 1fr) minmax(0, 2.4fr)`. Pide la carga al montarse.

El campo del modelo es un `select`:

| Situación | Qué se ve |
| --- | --- |
| Cargando, sin lista | el `select` con el modelo actual como única opción y «Buscando modelos…» (`role="status"`) |
| Lista de Claude | cada opción, su `name` |
| Lista de OpenCode | un `optgroup` por proveedor; cada opción, la parte tras la primera barra |
| El modelo guardado no está en la lista | primera opción «<id> (no disponible)», elegida; no se cambia solo |
| Sin modelo elegido | «Elige un modelo», opción vacía elegida |
| Problema de esa CLI o fallo del comando | un campo de texto con el modelo, el motivo y el botón «Volver a buscar» (`type="button"`; «Reintentar» ya relanza la ejecución en esa pantalla) |

Motivos: «Claude no está instalado.», «Claude ha tardado demasiado en responder.», «No se han podido detectar los modelos de Claude.» y lo mismo con OpenCode. Mientras se reintenta, el campo de texto sigue y el botón dice «Buscando…», desactivado. Un `name` repetido entre identificadores distintos se muestra con el identificador entre paréntesis.

Al cambiar de CLI, el modelo queda sin elegir, salvo que antes se hubiera elegido uno para esa CLI en el mismo formulario: entonces vuelve ese. Nunca se elige uno por el usuario. El modelo guardado cuenta como elegido: Claude, OpenCode y otra vez Claude devuelve el de partida.

Lo recordado vive en `ModelFields` y empieza con el `choice` con el que se monta. `ProjectSettings` lo envuelve en `{#key formVersion}`, un contador que aumenta cada vez que se reasigna `form` entero (otro proyecto, «Descartar cambios», guardado). `HelpDecision`, en `{#key currentRunId}`; «Cerrar» desmonta el formulario y olvida lo recordado, pero conserva la elección actual.

El aviso de un modelo vacío lo pone el motor: «Elige un modelo.», en `src-tauri/src/projects.rs` y en los tres campos de `validate_models` de `src-tauri/src/runs.rs`.

Varios `ModelFields` a la vez hacen una sola consulta. Que un modelo figure en la lista no garantiza que la cuenta pueda usarlo: ese error se sigue tratando en «Necesita tu ayuda».

## 3. Icono

Emblema del logo del usuario, sin textos, sobre su fondo oscuro. `assets/logo.jpg` es el original; `assets/icon.png`, la versión para el README; `ui/src/assets/icon.png`, la de la pantalla de bienvenida, donde va encima del título a 96px con `alt=""`. Los de `src-tauri/icons` salen de `tauri icon`.

## 4. Desplazamiento

Un elemento absoluto (por ejemplo, una etiqueta oculta) dentro de un panel sin posición se coloca respecto a la ventana y le añade una zona vacía por la que se desplazaba toda la pantalla. Cada panel con desplazamiento lleva `position: relative`, `html` y `body` no se desplazan y `scroll.test.ts` lo vigila.
