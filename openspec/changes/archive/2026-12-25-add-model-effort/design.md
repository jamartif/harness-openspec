## Context

Comprobado el 25-12-2026 con las CLI instaladas:

| CLI | Cómo se pide | Niveles por modelo |
| --- | --- | --- |
| Claude | `--effort <nivel>` | En la respuesta `initialize` que ya se consulta: `supportsEffort` y `supportedEffortLevels` |
| Codex | `-c model_reasoning_effort="<nivel>"` | En `codex debug models`, que ya se consulta: `supported_reasoning_levels[].effort` y `default_reasoning_level` |
| OpenCode | `-m proveedor/modelo#nivel` | No salen en `opencode models`. Sí en `GET /api/model` de su servidor: `data[].variants[].id` y `experimental.defaultVariant` |
| Copilot | `--reasoning-effort <nivel>` | No los publica. Con `auto`, el único modelo de esta cuenta, rechaza cualquier nivel |

OpenCode termina con error si la variante no existe. Un servidor de OpenCode recién arrancado responde `data: []` durante un momento y después publica su catálogo por partes: en una prueba, la primera respuesta con datos traía 9 de 43 modelos.

## Decisions

### 1. El esfuerzo forma parte de la elección

`ModelChoice` gana `effort: Option<String>`, con `#[serde(default, skip_serializing_if = "Option::is_none")]`. `None` es «el del modelo» y no añade ningún argumento: los argumentos actuales no cambian ni en una letra. Es texto y no un enumerado porque cada CLI publica los suyos (OpenCode tiene `thinking`, Codex `ultra`).

Al formar parte de la igualdad, el mismo modelo con dos esfuerzos son dos elecciones: vale como refuerzo, tiene su fila en «Uso» y cambiarlo a medias cuenta como cambio de modelo.

`Display` y `FromStr` usan `cli:modelo#nivel`; sin nivel, `cli:modelo`. `FromStr` corta por el último `#` y rechaza un nivel no válido.

Un nivel válido tiene de 1 a 32 caracteres entre `a-z`, `0-9`, `-` y `_`, y no empieza por `-`. `harness_agents::valid_effort(&str) -> bool` lo comprueba. `execute` devuelve `AgentError::Failed("el esfuerzo elegido no es válido")` antes de arrancar nada si no lo cumple: el valor acaba en la configuración de Codex.

### 2. Niveles de cada modelo

`ModelOption` gana dos campos, en camelCase hacia la interfaz:

- `efforts: Option<Vec<String>>`: `None` si no se sabe, `Some([])` si el modelo no admite ninguno. En el orden de la CLI, sin repetidos y solo los válidos.
- `default_effort: Option<String>`: el de partida, si la CLI lo dice y está en la lista.

Claude: `supportedEffortLevels` si `supportsEffort` es `true`; `Some([])` si falta o es `false`. Codex: los suyos, o `None` si falta el campo. Copilot: siempre `None`.

### 3. OpenCode necesita un servidor un momento

`opencode models --standalone` sigue siendo la fuente de la lista. A la vez se piden los niveles:

1. `opencode serve --hostname 127.0.0.1 --port 0`, en la misma carpeta temporal y con el mismo entorno de solo lectura, más `OPENCODE_PASSWORD` con 32 bytes de `/dev/urandom` en hexadecimal.
2. La dirección sale de la línea `server listening on http://127.0.0.1:<puerto>`. Se acepta solo esa forma exacta.
3. `opencode api --server <dirección> GET /api/model`, con la misma contraseña en el entorno (nunca en los argumentos), hasta que estén todos los modelos de la lista, con 300 ms entre intentos. Si pasan 2 segundos sin modelos nuevos, se usa lo que haya; los que falten quedan con `efforts: None`.
4. Se cancela el servidor, pase lo que pase, y se espera a que termine su grupo de procesos.

Todo ello tiene 10 segundos como máximo, sin pasar del plazo general. Si algo falla, los modelos se ofrecen igual con `efforts: None`. Si falla la lista, no se espera a los niveles. De la respuesta solo se leen `providerID`, `id`, `variants[].id` y `experimental.defaultVariant`; el resto (cabeceras y datos de la organización) no se guarda ni se registra.

Se descarta usar `opencode api --standalone`: arranca un servidor por petición y siempre responde vacío. Se descarta su servidor de fondo: es del usuario y puede ser de otra versión.

### 4. Validación y mensajes

`normalize_models` recorta el esfuerzo; vacío pasa a `None`; no válido anota `models.<función>`: «Elige otro esfuerzo.». Si el refuerzo es igual al que implementa: «Elige un modelo distinto del que implementa, o el mismo con otro esfuerzo.».

No se comprueba en el servidor si el modelo admite el nivel: las listas pueden no estar. Si la CLI lo rechaza, la ejecución pide ayuda con su mensaje, como con cualquier fallo, y se puede cambiar desde «Cambiar modelos».

Los eventos dicen `(claude, modelo, esfuerzo high)`; sin esfuerzo, como hasta ahora. Igual el evento del refuerzo.

### 5. Interfaz

En `ModelFields`, un tercer desplegable «Esfuerzo para {función}». Aparece si el modelo elegido tiene niveles o si hay un esfuerzo guardado; si no, su columna queda vacía para que las filas sigan alineadas. Opciones:

- «El del modelo» (valor vacío), o «El del modelo (medio)» si se conoce el de partida.
- Los niveles, en el orden recibido: `none` «Ninguno», `minimal` «Mínimo», `low` «Bajo», `medium` «Medio», `high` «Alto», `xhigh` «Muy alto», `max` «Máximo»; cualquier otro, su identificador.
- Donde las etiquetas están ocultas (la configuración), cada opción empieza por «Esfuerzo:»: «Esfuerzo: alto».
- Un esfuerzo guardado que no esté entre los niveles sigue elegido. Si los niveles se conocen, con «(no disponible)».

Al elegir otro modelo, el esfuerzo se conserva si el nuevo lo admite. Si no, o si no se sabe, vuelve a «El del modelo» y se dice en un `role="status"`: «{modelo} no admite el esfuerzo «Alto»: se usará el del modelo.» o, si no se sabe, «No se sabe si {modelo} admite el esfuerzo «Alto»: se usará el del modelo.». El aviso desaparece con el siguiente cambio. Al cambiar de CLI se recupera el modelo recordado con su esfuerzo, sin aviso.

`ui/src/lib/effort.ts` reúne `effortLabel(id)`, `sameChoice(a, b)` y `choiceText(choice)`: el modelo y, si hay esfuerzo, `, esfuerzo alto`. Los usan «Uso», la barra de la ejecución, el resumen de entrega y la pantalla de especificaciones. Todo lo que copia, compara o firma una elección campo a campo (`config.ts`, `ProjectSettings`, `HelpDecision`, `usage.ts`, claves de `#each`) incluye el esfuerzo; sin definir y `null` son lo mismo. Un borrador guardado con un esfuerzo que no es texto se lee sin él.

## Risks

- Arrancar un servidor de OpenCode tarda unos segundos más. Se hace a la vez que la lista y con límite propio.
- Un `#` escrito a mano en un modelo de OpenCode ya elegía variante. Sigue funcionando mientras no se elija también un esfuerzo; en ese caso OpenCode lo rechaza y se ve el error.
