## Context

Cuatro mejoras de la sección 6.5 de `docs/PLAN.md`, observadas en ejecuciones reales:
1. En el primer cambio real de Ariadna, el redactor supuso tres nombres de modelos de Codex y advirtió de que no podía comprobarlos, pero el aviso quedó mezclado con las dudas habituales y no apareció en la barra de decisión.
2. Cuando una llamada a una CLI falla tras consumir tokens (por ejemplo, `InvalidReply` al faltar JSON válido, un error tras varios pasos, cancelación o tiempo agotado), `CliAgentRunner` y `Engine::measured_call` descartaban `Usage` y lo guardaban como desconocido, dejando esos tokens fuera del límite de la ejecución.
3. Con varios revisores en paralelo (sobre todo los cuatro de la revisión completa y los agentes propios), es frecuente que dos o más citen la misma frase por el mismo motivo.
4. `openspec validate` valida la forma del delta pero no comprueba que un requisito en `MODIFIED Requirements` o `REMOVED Requirements` exista en `openspec/specs/<capacidad>/spec.md`; hoy lo detectan los revisores y cuesta una ronda.

## Decisions

### 1. Tokens y coste en llamadas fallidas (`crates/agents` y `crates/core`)

```rust
impl Usage {
    pub const fn unknown() -> Self {
        Self { cost_usd: None, input_tokens: None, output_tokens: None, model: None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentCallError {
    pub error: AgentError,
    pub usage: Usage,
    pub duration_ms: Option<u64>,
}
```

- `harness_agents` reexporta `AgentCallError`.
- `AgentRunner` gana `run_with_usage(&self, req, cancel) -> BoxFuture<'a, Result<AgentReply, AgentCallError>>` con implementación por defecto que envuelve `self.run(req, cancel)` con `Usage::unknown()` y `duration_ms: None`.
- `CliAgentRunner` implementa `run_with_usage` (y su `run` delega en `run_with_usage` devolviendo `Err(e.error)`).
- Extracción de `Usage` parcial cuando una llamada no termina en `Ok`:
  - **Claude** (`claude::parse_with_usage` o devolviendo `Result<ParsedReply, (AgentError, Usage)>`): si `result_object(stdout)` existe, lee `usage_from(&object)` incluso cuando `is_error == true` o falta `structured_output`. Si `is_error == true`, `input_tokens.is_none()`, `output_tokens.is_none()` y `cost_usd == Some(0.0)` (como en un 404 inmediato con `modelUsage: {}`), `cost_usd` queda en `None` para no confundir «no ejecutado» con coste cero. En `TimedOut`, `Cancelled` o `Stopped` también intenta extraer `usage_from` de `stdout` si hubiera objeto `result`.
  - **Codex**: acumula `input_tokens` y `output_tokens` de todos los eventos `turn.completed` presentes en `stdout` (con `saturating_add` cuando haya más de un turno), y conserva ese `Usage` aunque después haya `turn.failed`, `error`, código distinto de cero, falta de texto, `InvalidReply`, `TimedOut`, `Cancelled` o `Stopped`.
  - **Copilot**: lee siempre `usage.json` (`read_usage_tokens`) y `responded_model` (si difiere de `requested_model`) de `stdout`, conservándolos tanto en errores de `copilot::parse` como en `TimedOut`, `Cancelled` o `Stopped`.
  - **OpenCode**: conserva los `input_tokens`, `output_tokens` y `cost_usd` (distinto de `0.0`) acumulados en los eventos `step_finish` previos aunque la salida contenga un evento `error`, código distinto de cero, texto vacío, `InvalidReply`, `TimedOut`, `Cancelled` o `Stopped`.
- En `Engine::measured_call` (`crates/core/src/engine/calls.rs`): usa `self.runner.run_with_usage(request, cancel).await`. Si devuelve `Err(failed)`, guarda `ok: false`, `usage: failed.usage` y `duration_ms: failed.duration_ms.unwrap_or_else(...)`. Así `Run::tokens_used()` suma automáticamente los tokens informados de las llamadas fallidas para `token_limit_help` y `UsageReport`.

### 2. Requisitos modificados o retirados que no existen (`crates/core/src/spec_changes.rs` y `engine/draft.rs`)

En `crates/core/src/spec_changes.rs` (y reexportado en `crates/core/src/lib.rs`):

```rust
pub fn check_delta_targets(capability: &str, current: Option<&str>, delta: &str) -> Vec<String>;
```

- Usa el mismo `parse_blocks` e `is_section` que `spec_changes` (respetando bloques de código cercados y mayúsculas/espacios en encabezados).
- Recorre los bloques del `delta` cuya sección sea `MODIFIED Requirements` o `REMOVED Requirements`:
  - Si `current` es `None` (no existe `openspec/specs/<capability>/spec.md`):
    - En `MODIFIED Requirements`: `"en «{capability}» no existe especificación vigente: el requisito «{name}» no puede ir en MODIFIED Requirements (usa ADDED Requirements)"`.
    - En `REMOVED Requirements`: `"en «{capability}» no existe especificación vigente: el requisito «{name}» no puede ir en REMOVED Requirements"`.
  - Si `current` es `Some(text)`: obtiene la lista en orden (sin duplicados) de nombres de requisitos vigentes con `requirement_blocks(text)`. Si `name` no está entre ellos:
    - Formatea `vigentes`: `"ninguno"` si la lista está vacía, o los nombres entre `«…»` unidos por `", "`.
    - En `MODIFIED Requirements`: `"en «{capability}», el requisito «{name}» está en MODIFIED Requirements pero no existe en la especificación vigente (requisitos vigentes: {vigentes}; si es nuevo, usa ADDED Requirements)"`.
    - En `REMOVED Requirements`: `"en «{capability}», el requisito «{name}» está en REMOVED Requirements pero no existe en la especificación vigente (requisitos vigentes: {vigentes})"`.
- En `crates/core/src/engine/draft.rs` (`attempt_draft`), justo después de `check_draft(&draft, rules)` y antes de construir tareas o escribir en disco:
  - Para cada `spec` de `&draft.specs`, lee `ws.work().join("openspec/specs").join(&spec.capability).join("spec.md")`: `Ok(text)` → `Some(text)`, `NotFound` → `None`, otro `io::Error` → `PhaseError::help("No se pudo leer la especificación vigente", err.to_string())`.
  - Acumula `check_delta_targets(&spec.capability, current.as_deref(), &spec.content)`. Si no está vacío, devuelve `DraftAttempt::Retry(RetryInfo { reason: "El borrador modifica o retira un requisito que no existe", errors: errors.join("\n"), previous: reply.text, wrote: false })`.

### 3. Datos sin comprobar (`unverified`) en el motor y la interfaz

- `DraftOutput` (`crates/core/src/openspec.rs`) y `Change` (`crates/core/src/model.rs`) ganan:
  ```rust
  #[serde(default)]
  pub unverified: Vec<String>,
  ```
- `draft_schema` añade `"unverified"` a `required` y `"unverified": { "type": "array", "items": { "type": "string" } }` a `properties` en ambos tipos (`Change` y `Bug`).
- Al construir `Change` en `draft.rs`, `unverified` recorta espacios y descarta cadenas vacías (`draft.unverified.into_iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()`).
- En `crates/core/prompts/draft.md` y `draft-bug.md`, bajo `QUÉ ENTREGAR`:
  - `unverified`: datos técnicos externos al repositorio y a los documentos entregados que la propuesta da por buenos sin haberlos podido comprobar (nombres de modelos, opciones de una CLI, rutas o contratos de un servicio externo, variables o tablas que no aparecen en el código). Vacío si todo lo que afirma la propuesta está comprobado en la copia o en los documentos. Uno por elemento, indicando qué dato se da por bueno y dónde habría que comprobarlo; las dudas de negocio para el usuario van en `openQuestions`, no aquí.
- En `ui/src/lib/api.ts`: `Change` gana `unverified?: string[];`.
- En `ui/src/lib/SpecSummary.svelte`:
  - `const unverified = $derived((change?.unverified ?? []).filter((item) => typeof item === 'string' && item.trim() !== ''));`
  - Justo antes del bloque `questions.length > 0` («He supuesto…»), si `unverified.length > 0`:
    ```svelte
    <section class="assumptions unverified" aria-label="Sin comprobar">
      <h2>
        {unverified.length === 1
          ? '1 dato sin comprobar'
          : `${unverified.length} datos sin comprobar`}
      </h2>
      <p class="muted unverified-note">
        El agente no ha podido verificar esto en el repositorio ni en los documentos.
      </p>
      {#each unverified as item, index (index)}
        <div class="assumption">
          <Markdown source={item} />
        </div>
      {/each}
    </section>
    ```
- En `ui/src/lib/RunView.svelte` (`barNotices`, dentro de `if (run.phase.name === 'awaitingSpec')`):
  - Si `unverified.length > 0` (`(run.change?.unverified ?? []).filter((item) => item.trim() !== '')`):
    añade un aviso `{ key: 'unverified', tone: 'warning', text: unverified.length === 1 ? 'La propuesta da por bueno 1 dato sin comprobar.' : \`La propuesta da por buenos ${unverified.length} datos sin comprobar.\`, items: unverified, action: { tab: 'resumen' }, role: 'status' }`.

### 4. Agrupar hallazgos repetidos entre revisores (`crates/core` y `ui`)

Dos hallazgos de un **mismo** revisor en la misma revisión nunca se fusionan entre sí. Solo se agrupan hallazgos procedentes de **distintos revisores** de la misma ronda cuando señalan el mismo punto, usando una regla determinista idéntica en Rust (`crates/core/src/findings.rs`) y TypeScript (`ui/src/lib/findings.ts`):

1. **Normalización**:
   - Quitar tildes comunes (`áàäâ→a`, `éèëê→e`, `íìïî→i`, `óòöô→o`, `úùüû→u`) y pasar a minúsculas (conservando `ñ` y dígitos).
   - `norm_quote(text)`: normalizar, sustituir cualquier carácter no alfanumérico por espacio, colapsar espacios, recortar y quitar prefijos iniciales de escenario si aparecen (`"when "`, `"then "`, `"and "`, `"given "`, `"requirement "`).
   - `keywords(text)`: conjunto de palabras alfanuméricas normalizadas que tengan algún dígito **o** longitud ≥ 3 y no estén en la lista cerrada de palabras vacías (`para`, `como`, `esta`, `este`, `esto`, `estos`, `estas`, `pero`, `porque`, `cuando`, `donde`, `sobre`, `entre`, `desde`, `hasta`, `tiene`, `tienen`, `puede`, `pueden`, `debe`, `deben`, `dice`, `dicen`, `queda`, `quedan`, `falta`, `faltan`, `define`, `definen`, `definir`, `fija`, `fijan`, `fijar`, `indica`, `indican`, `especifica`, `especificacion`, `propuesta`, `cambio`, `tarea`, `tareas`, `archivo`, `archivos`, `codigo`, `funcion`, `funciones`, `caso`, `casos`, `valor`, `valores`, `ningun`, `ninguna`, `ninguno`, `algun`, `alguna`, `alguno`, `solo`, `tambien`, `mismo`, `misma`, `otro`, `otra`, `otros`, `otras`, `cada`, `todo`, `toda`, `todos`, `todas`, `hace`, `hacer`, `sera`, `sean`, `sino`, `aqui`, `alli`, `tres`, `dos`, `uno`, `una`, `unos`, `unas`, `los`, `las`, `del`, `por`, `con`, `sin`, `que`, `hay`, `mas`, `muy`, `bien`, `mal`, `asi`, `shall`, `must`, `when`, `then`, `and`).
2. **Coincidencia `same_finding(a, b)`**:
   - Sean `qa = norm_quote(a.quote)`, `qb = norm_quote(b.quote)`, `pa = keywords(a.problem)`, `pb = keywords(b.problem)`, `shared_p = |pa ∩ pb|`.
   - **Criterio A (misma cita o una contenida en la otra)**:
     `(!qa.is_empty() && qa == qb) || (qa.chars().count().min(qb.chars().count()) >= 16 && (qa.contains(&qb) || qb.contains(&qa)))`, **y** `(shared_p >= 1 || pa.is_empty() || pb.is_empty())`.
   - **Criterio B (mismo problema concreto sobre texto relacionado)**:
     `shared_q = |keywords(a.quote) ∩ keywords(b.quote)| >= 1`, `shared_p >= 2` y `shared_p * 100 / |pa ∪ pb|.max(1) >= 40`.
3. **Agrupación**:
   - Se recorren las revisiones en orden; cada hallazgo busca el primer grupo que **no** tenga ya un hallazgo de ese mismo revisor (`source_id`) y cuyo primer miembro (o cualquiera de sus miembros) cumpla `same_finding`. Si lo encuentra, se une; si no, abre grupo.
   - `blocking`: `true` si algún miembro del grupo es `blocking`.
   - Representante: el primer miembro `blocking` si el grupo es bloqueante; si no, el primero. Si su `suggestion` está en blanco y otro miembro tiene `suggestion` no vacía, toma la primera `suggestion` no vacía.
   - Orden final: los grupos `blocking` primero, manteniendo el orden relativo de primera aparición.
- **En Rust (`crates/core/src/findings.rs`)**:
  - `pub fn merge_findings<'a>(reviews: impl IntoIterator<Item = (&'a str, &'a [Finding])>) -> Vec<Finding>` devuelve los representantes agrupados.
  - En `crates/core/src/engine/draft.rs` (`base_feedback`) y `crates/core/src/engine/review_diff.rs` (al reunir los `blocking` de la ronda para la tarea de corrección): se agrupan los hallazgos de las revisiones de esa ronda con `merge_findings` (clave de revisor `format!("{:?}:{}", review.kind, review.agent.as_deref().unwrap_or(""))`) y luego se filtran los `blocking`, para no enviar el mismo punto repetido tres o cuatro veces.
- **En la interfaz (`ui/src/lib/findings.ts` y `Reviews.svelte`)**:
  - `GroupedFinding` extiende `Finding` con `reviewers?: string[]` (nombres legibles de quienes coinciden, p. ej. `['Comprensión', 'Diseño']`) y `variants?: Array<{ reviewer: string; blocking: boolean; quote: string; problem: string; suggestion: string }>` (los demás miembros del grupo cuando `reviewers.length > 1`).
  - `latestFindings(reviews, agents)` devuelve `GroupedFinding[]` agrupando sobre `latestReviews(reviews, agents)`.
  - En `Reviews.svelte`:
    - Si `(finding.reviewers?.length ?? 0) > 1`, la cabecera del hallazgo muestra `{finding.blocking ? 'Bloqueante' : 'Menor'} · {joinNames(finding.reviewers)}` (por ejemplo, `Bloqueante · Comprensión y Diseño` o `Menor · Comprensión, Simplicidad y Diseño`).
    - Si `(finding.variants?.length ?? 0) > 0`, debajo del hallazgo muestra un `<details class="finding-variants"><summary>{variants.length === 1 ? 'Otra redacción (1)' : \`Otras redacciones (${variants.length})\`}</summary>…</details>` con el nombre del revisor, el problema y (si la hay) la sugerencia de cada variante.
  - En `FindingPicker.svelte`: si `(finding.reviewers?.length ?? 0) > 1`, añade tras el problema un texto tenue `({joinNames(finding.reviewers)})`.
  - En `SpecDecision.svelte` y `ResultDecision.svelte`: pasan `view.run.agents ?? []` a `latestFindings(...)`.
