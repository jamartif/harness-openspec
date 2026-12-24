## 1. Decisiones

- **El refuerzo lo elige el usuario y solo actúa si falla la verificación.** Que un modelo no esté disponible, agote el tiempo o devuelva un error sigue deteniendo la ejecución: no se sustituye un modelo por otro sin que lo haya configurado.
- **Límite en tokens, no en dinero.** Las cuatro CLI informan de tokens; solo Claude y, a veces, OpenCode, del coste.
- **El límite se comprueba entre tareas y fases, no dentro.** Cortar entre dos intentos perdería las ediciones. A cambio puede rebasarse en lo que gaste la fase en curso, y se dice.
- **El informe se calcula al pedirlo** con las ejecuciones guardadas. Sin base de datos.

## 2. Datos (`crates/core/src/model.rs`)

Todos los campos nuevos llevan `serde(default)`: las ejecuciones y los proyectos guardados se siguen leyendo.

```rust
pub struct Models { …, pub escalation: Option<ModelChoice> }       // Default: None
pub struct ProjectConfig { …, pub token_limit: Option<u64> }       // Default: None
pub struct Run {
    …,
    pub attempts: Vec<AttemptRecord>,
    pub attempts_complete: bool, // true en Engine::start; false en las guardadas antes
    pub tokens_accepted: u64,   // tokens gastados cuando el usuario decidió seguir
}
pub struct AttemptRecord {
    pub choice: ModelChoice,       // el que hizo el intento
    pub implementer: ModelChoice,  // run.models.implementer en ese momento
    pub attempt: u8, pub escalated: bool, pub passed: bool,
}
pub struct Help { …, pub token_limit: bool }                        // la detuvo el límite
```

En JSON van en camelCase, como el resto. Los campos vacíos se escriben como `null` o `[]`.

`Run::tokens_used() -> u64`: suma de entrada y salida de `run.calls`, con los desconocidos como 0 y sin desbordar.

`Models::effective_escalation() -> Option<&ModelChoice>`: `None` si no hay refuerzo o si CLI y modelo son iguales a los de `implementer`.

## 3. Tercer intento (`engine/implement.rs`)

| Intento | Modelo | Ediciones anteriores | Si falla la verificación |
| --- | --- | --- | --- |
| 1 | `implementer` | copia limpia | intento 2 |
| 2 | `implementer` | se conservan | con refuerzo, intento 3; sin él, ayuda |
| 3 | refuerzo | se conservan | ayuda |

- El intento 3 recibe el mismo prompt que el 2, con `last_failure` del intento 2 (`attempt >= 2`), y se llama «Implementador de refuerzo» en los sucesos. Sigue siendo `Role::Implementer`.
- Suceso al pasar al 3 (`Warning`): «La tarea N falló en el segundo intento; lo intenta el modelo de refuerzo (cli, modelo)».
- Motivo de la ayuda: «La tarea N falló en el segundo intento», como ahora, o «La tarea N también falló con el modelo de refuerzo».
- Vale para todas las tareas: reproducción de un bug, corrección de hallazgos y ajustes pedidos.
- Si en el intento 3 no hay refuerzo efectivo, se usa `implementer`. Es solo una defensa: `retry` vuelve al intento 1 y la ventana no admite un refuerzo igual al que implementa.
- Tras un cierre se repite el intento 3 desde el último commit, como ocurre hoy con el 2.
- Al terminar cada intento con resultado (`Success` o `Failed`) se añade un `AttemptRecord` con el modelo usado; `escalated` es verdadero si lo hizo el refuerzo. Una cancelación o un error del agente no lo añade. Se guarda con el `save` del bucle, que también ocurre cuando la fase pide ayuda.

## 4. Límite de tokens (`engine/mod.rs`)

En `run_until`/el bucle que avanza, antes de ejecutar una fase que llama a agentes (`Drafting`, `ReviewingSpec`, `Implementing { attempt: 1 }`, `ReviewingDiff`): si `run.project.token_limit` es `Some(limit)` y `tokens_used − tokens_accepted >= limit`, pasa a `NeedsHelp` con `resume_phase` = esa fase, `token_limit: true` y

- motivo: «La ejecución ha llegado a su límite de tokens»;
- detalle: «Límite: L. Usados desde la última vez que decidiste seguir: U. En total: T. Para seguir, continúa: podrá usar otros L antes de volver a parar.», y si hay llamadas sin tokens informados, «N llamadas no informaron de sus tokens y no se cuentan.» (o «1 llamada no informó de sus tokens y no se cuenta.»). Si no se ha continuado nunca, «Límite: L. Usados: U.». Números con punto de millares. No informa de sus tokens la llamada a la que le falta la entrada o la salida.

No se anotan los sucesos de inicio y fin de esa fase, sino un `Warning` con el motivo. No se llama a ningún agente ni se toca la copia.

Todo `retry` o `revise` aceptado pone `tokens_accepted = tokens_used()`: reintentar tras un fallo también es decidir seguir, y no debe pararse antes de llamar al agente. `decide` no lo cambia. `revise` se rechaza con `WrongPhase` si `help.token_limit`: no hay fallo que corregir.

El límite forma parte de la configuración que guarda la ejecución. Cambiarlo afecta a las nuevas y a las que se reintenten desde la preparación, como el resto.

## 5. Informe (`crates/core/src/usage.rs`)

`usage_report(runs: &[Run]) -> UsageReport`, función pura:

```rust
pub struct UsageReport { pub runs: usize, pub mixed_runs: usize, pub implementers: Vec<ImplementerUsage>, pub models: Vec<ModelUsage> }
pub struct ImplementerUsage {
    pub choice: ModelChoice,       // attempts[].implementer
    pub runs: usize, pub delivered: usize,
    pub tasks: usize,              // intentos con passed
    pub first_try: usize,          // passed con attempt == 1
    pub escalated: usize,          // passed con escalated
    pub blocking: usize,           // bloqueantes en diff_reviews
    pub calls: usize,
    pub tokens: u64,               // de todas las llamadas de la ejecución
    pub calls_without_tokens: usize,
    pub cost_usd: Option<f64>,     // suma de lo informado; None si nada lo informó
    pub calls_without_cost: usize,
}
pub struct ModelUsage {
    pub role: Role, pub choice: ModelChoice,
    pub calls: usize, pub failed: usize,
    pub input_tokens: u64, pub output_tokens: u64, pub calls_without_tokens: usize,
    pub cost_usd: Option<f64>, pub calls_without_cost: usize, pub duration_ms: u64,
}
```

- `implementers` solo cuenta ejecuciones con `attempts_complete` y algún `AttemptRecord`; así no se mezclan con las anteriores a este cambio ni con las que no llegaron a implementar. Si en una ejecución cambió el `implementer`, no se puede repartir su gasto: queda fuera y suma en `mixed_runs`. `runs` (total) cuenta las que tienen alguna llamada.
- `calls_without_tokens`: llamadas en las que falta la entrada **o** la salida. Lo informado se suma.
- Se incluyen las descartadas: también gastaron.
- Orden: `implementers` por `tasks` de mayor a menor; `models` por función (redactar, revisar, implementar) y tokens de mayor a menor. A igualdad, por CLI y modelo.

Una tarea que falló, se reintentó desde la ayuda y salió bien cuenta como `first_try` solo si pasó en el primer intento de esa vuelta y no hubo ningún fallo inmediatamente anterior en la ejecución: `first_try` exige que el registro anterior de `run.attempts` no exista o tenga `passed`.

## 6. Ventana (`src-tauri`)

- `validate_models` y la validación del proyecto comparten reglas: si hay refuerzo, su modelo no puede estar en blanco (`models.escalation`: «Elige un modelo.») ni ser igual que el que implementa (misma CLI y modelo; `models.escalation`: «Elige un modelo distinto del que implementa.»). Se recorta como los demás.
- `config.tokenLimit`: `null` (sin límite) o entre 10 000 y 1 000 000 000. Fuera de rango, error `tokenLimit`: «Escribe un número entre 10 000 y 1 000 000 000.»
- `project_usage(id) -> ProjectUsage { report: UsageReport, warnings: Vec<String> }`, en camelCase, con las ejecuciones cuyo repositorio es el del proyecto. Las ilegibles se señalan como en `list_runs`.

## 7. Interfaz

**Configuración, «Modelos».** Tras las tres funciones, una casilla «Usar un modelo de refuerzo» con el texto «Si una tarea falla dos veces, este modelo lo intenta una vez más. Conviene que sea más potente.» Al marcarla aparece `ModelFields` con el rótulo «Refuerzo», la CLI del que implementa y el modelo sin elegir. Al desmarcarla se guarda `null`.

**Configuración, «Límite de tokens»**, sección nueva tras «Modelos»: casilla «Parar al llegar a un número de tokens» y, si está marcada, un campo numérico (por defecto 2 000 000) con el texto «Cuenta la entrada y la salida de todos los agentes de una ejecución. Se comprueba entre tareas, así que puede pasarse un poco. Se aplica a las ejecuciones nuevas y a las que se reintenten desde la preparación.» Con la casilla marcada se envía el entero escrito o `0` si está vacío, es negativo, tiene decimales o no es un número, para que responda el error `tokenLimit`; `null` solo significa casilla desmarcada.

Los dos entran en el borrador, en «Hay cambios sin guardar» y en los errores por campo. Un borrador guardado sin ellos se lee como desactivados.

**Ayuda.** «Cambiar modelos» muestra también la casilla y el campo del refuerzo; reintentar envía el refuerzo vigente aunque no se cambie. Si `help.tokenLimit`, el botón principal dice «Seguir», no aparece «Corregir la propuesta» y el resto no cambia.

**Progreso** (`RunView`). Con `attempt === 3` y refuerzo distinto del que implementa, el título añade «con el modelo de refuerzo» donde hoy dice «Segundo intento», y la nota con el modelo que trabaja usa `run.models.escalation`. Sin refuerzo, «Tercer intento» e `implementer`.

**Resumen de lo entregado.** Encima de la tabla: «N de M tareas a la primera», y si las hay, «K con el modelo de refuerzo», con las mismas reglas de la sección 5. Sin `attempts` o con `attemptsComplete` falso, nada.

**Uso** (`ProjectUsage.svelte`), pantalla propia que se abre con el botón «Uso» junto a «Configuración» y tiene «Volver a <proyecto>»:

- Título «Uso de <proyecto>» y «N ejecuciones».
- «Modelos que implementan»: una fila por `implementers` con Modelo, Ejecuciones, Entregadas, Tareas, A la primera («7 de 9»), Con refuerzo, Bloqueantes, Tokens por tarea (`tokens / tasks`, «—» sin tareas) y Coste por tarea (`costUsd / tasks`, «—» sin tareas). Debajo: «Los tokens y el coste incluyen redactar y revisar.» y, si `mixedRuns > 0`, «N ejecuciones cambiaron de modelo a medias y no se comparan.»
- «Todos los modelos»: una fila por `models` con Función, Modelo, Llamadas, No terminadas, Entrada, Salida, Coste y Tiempo.
- Un coste con llamadas sin informar se muestra como «0,52 USD y 3 llamadas sin informar»; si ninguna informa, «desconocido». Nunca como cero. Las llamadas sin informar son las de toda la fila, también junto a un valor por tarea. Lo mismo para los tokens: «desconocido» si suman 0 y `callsWithoutTokens === calls`.
- `warnings`, sobre las tablas y también en el estado vacío: «Hay ejecuciones que no se han podido leer; pueden ser de otro proyecto:» y la lista.
- Números con separador de millares en español (`Intl.NumberFormat('es')`, `useGrouping: 'always'`).
- Vacío: «Todavía no hay ejecuciones que medir.» Error de carga con «Reintentar». Se vuelve a pedir al abrir la pantalla.
- Tablas con desplazamiento horizontal propio, como la de lo entregado.

**Contrato JSON.** `run.attempts: [{choice, implementer, attempt, escalated, passed}]`, `run.attemptsComplete`, `run.tokensAccepted`, `run.help.tokenLimit`, `models.escalation`, `config.tokenLimit`. `ProjectUsage`: `{report: {runs, mixedRuns, implementers: [{choice, runs, delivered, tasks, firstTry, escalated, blocking, calls, tokens, callsWithoutTokens, costUsd, callsWithoutCost}], models: [{role, choice, calls, failed, inputTokens, outputTokens, callsWithoutTokens, costUsd, callsWithoutCost, durationMs}]}, warnings: [string]}`. La interfaz trata los campos nuevos de `run`, `models` y `config` como opcionales.

## 8. Riesgos

- **El refuerzo parte de ediciones malas.** Se conservan porque la salida del fallo habla de ellas; el modelo puede rehacerlas.
- **La comparación no es un experimento.** Las tareas de cada modelo son distintas y hay pocas. La pantalla da cifras, no recomendaciones.
