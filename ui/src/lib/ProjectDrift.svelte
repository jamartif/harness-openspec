<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    cancelDrift,
    CLI_NAMES,
    driftState,
    startDrift,
    toAppError,
    type CapabilityDrift,
    type Difference,
    type DifferenceKind,
    type DriftAction,
    type DriftPriority,
    type DriftState,
    type Project,
  } from './api';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import {
    getRequestDraft,
    setRequestDepthDraft,
    setRequestDraft,
    setRequestKindDraft,
    type RequestKind,
  } from './drafts';
  import { choiceText } from './effort';
  import { integer, relativeTime } from './format';
  import { costText, tokensText } from './usage';

  type Props = {
    project: Project;
    onBack?: () => void;
    /** La petición ya está guardada en los borradores del proyecto. */
    onPrepared?: () => void;
  };

  let { project, onBack, onPrepared }: Props = $props();

  const PRIORITY_LABELS: Record<DriftPriority, string> = {
    high: 'Alta',
    medium: 'Media',
    low: 'Baja',
  };
  const PRIORITY_ORDER: Record<DriftPriority, number> = {
    high: 0,
    medium: 1,
    low: 2,
  };
  const KIND_LABELS: Record<DifferenceKind, string> = {
    missing: 'Falta en el código',
    deviation: 'El código hace otra cosa',
  };
  const ACTION_LABELS: Record<DriftAction, string> = {
    code: 'Corregir el código',
    spec: 'Corregir la especificación',
  };

  type Prepared = {
    text: string;
    kind: RequestKind;
    trigger: HTMLButtonElement;
  };

  let drift = $state<DriftState | null>(null);
  let loadError = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let starting = $state(false);
  let cancelling = $state(false);
  let pending = $state<Prepared | null>(null);
  let startButton = $state<HTMLButtonElement>();
  let cancelButton = $state<HTMLButtonElement>();

  // `generation` cambia con el proyecto o al cerrar; `sequence`, en cada consulta.
  let generation = 0;
  let sequence = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;

  function stopPolling() {
    if (timer !== null) clearTimeout(timer);
    timer = null;
  }

  async function load(id: string) {
    const current = ++sequence;
    stopPolling();
    try {
      const result = await driftState(id);
      if (current !== sequence) return;
      drift = result;
      loadError = null;
    } catch (error) {
      if (current !== sequence) return;
      loadError = toAppError(error).message;
    }
    if (drift?.working) timer = setTimeout(() => void load(id), 2000);
  }

  function reset() {
    generation += 1;
    sequence += 1;
    stopPolling();
  }

  const projectId = $derived(project.id);

  $effect(() => {
    const id = projectId;
    untrack(() => {
      reset();
      drift = null;
      loadError = null;
      actionError = null;
      starting = false;
      cancelling = false;
      pending = null;
      void load(id);
    });
  });

  onDestroy(reset);

  async function start() {
    if (starting) return;
    const id = project.id;
    const current = generation;
    starting = true;
    actionError = null;
    try {
      await startDrift(id);
    } catch (error) {
      if (current !== generation) return;
      actionError = toAppError(error).message;
    }
    if (current !== generation) return;
    await load(id);
    if (current !== generation) return;
    starting = false;
    await tick();
    (cancelButton ?? startButton)?.focus();
  }

  async function cancel() {
    if (cancelling) return;
    const id = project.id;
    const current = generation;
    cancelling = true;
    actionError = null;
    try {
      await cancelDrift(id);
    } catch (error) {
      if (current !== generation) return;
      actionError = toAppError(error).message;
    }
    if (current !== generation) return;
    await load(id);
    if (current !== generation) return;
    cancelling = false;
    await tick();
    (startButton ?? cancelButton)?.focus();
  }

  const working = $derived(drift?.working ?? false);
  const report = $derived(drift?.report ?? null);
  const capabilities = $derived(report?.capabilities ?? []);
  const failed = $derived(capabilities.filter((item) => item.error !== null));
  const checked = $derived(
    capabilities.filter(
      (item) => item.error === null && item.requirements > 0,
    ),
  );
  const different = $derived(
    checked.filter((item) => item.differences.length > 0),
  );
  const matching = $derived(
    checked.filter((item) => item.differences.length === 0),
  );
  const empty = $derived(
    capabilities.filter(
      (item) => item.error === null && item.requirements === 0,
    ),
  );

  const summary = $derived.by(() => {
    const total = checked.length;
    const errors = failed.length;
    const count = different.reduce(
      (sum, item) => sum + item.differences.length,
      0,
    );
    const scope =
      total === 1
        ? 'la única capacidad comprobada'
        : `las ${integer(total)} capacidades comprobadas`;
    if (count > 0) {
      const noun = count === 1 ? 'diferencia' : 'diferencias';
      const where =
        total === 1 ? scope : `${integer(different.length)} de ${scope}`;
      return `${integer(count)} ${noun} en ${where}.`;
    }
    if (errors === 0) {
      return total === 0
        ? 'No hay requisitos que comprobar.'
        : 'Todo coincide.';
    }
    const unchecked = `${integer(errors)} no se ${errors === 1 ? 'ha' : 'han'} podido comprobar.`;
    return total === 0
      ? unchecked
      : `Sin diferencias en ${scope}; ${unchecked}`;
  });
  const noDifferences = $derived(
    checked.length > 0 && different.length === 0,
  );

  const spend = $derived.by(() => {
    const calls = report?.calls ?? [];
    let input = 0;
    let output = 0;
    let withoutTokens = 0;
    let total: number | null = null;
    let withoutCost = 0;
    for (const { usage } of calls) {
      input += usage.inputTokens ?? 0;
      output += usage.outputTokens ?? 0;
      if (usage.inputTokens === null || usage.outputTokens === null) {
        withoutTokens += 1;
      }
      if (usage.costUsd === null) withoutCost += 1;
      else total = (total ?? 0) + usage.costUsd;
    }
    const count = calls.length;
    const parts = [
      `${integer(count)} ${count === 1 ? 'llamada' : 'llamadas'}`,
    ];
    if (count > 0) {
      parts.push(
        `tokens de entrada: ${tokensText(input, input, withoutTokens, count)}`,
        `tokens de salida: ${tokensText(output, output, withoutTokens, count)}`,
        `coste: ${costText(total, withoutCost)}`,
      );
    }
    return parts.join(' · ');
  });

  function byPriority(item: CapabilityDrift): Difference[] {
    return [...item.differences].sort(
      (a, b) => PRIORITY_ORDER[a.priority] - PRIORITY_ORDER[b.priority],
    );
  }

  function actions(difference: Difference): DriftAction[] {
    return difference.action === 'spec' ? ['spec', 'code'] : ['code', 'spec'];
  }

  function names(list: CapabilityDrift[]): string {
    return list.map((item) => item.name).join(', ');
  }

  function prepare(
    capability: string,
    difference: Difference,
    action: DriftAction,
    trigger: HTMLButtonElement,
  ) {
    const { requirement } = difference;
    // El texto pone su propio punto detrás del resumen.
    const what = difference.summary.trim().replace(/\.+$/, '');
    const next: Prepared =
      action === 'code'
        ? {
            text: `El código no cumple el requisito «${requirement}» de la especificación «${capability}»: ${what}. Corrige el código para que lo cumpla.`,
            kind: difference.kind === 'deviation' ? 'bug' : 'change',
            trigger,
          }
        : {
            text: `El requisito «${requirement}» de la especificación «${capability}» no describe lo que hace el código: ${what}. Corrige la especificación sin cambiar el comportamiento del código.`,
            kind: 'change',
            trigger,
          };
    if (getRequestDraft(project.id).trim() !== '') pending = next;
    else write(next);
  }

  function write(prepared: Prepared) {
    setRequestDraft(project.id, prepared.text);
    setRequestKindDraft(project.id, prepared.kind);
    setRequestDepthDraft(project.id, 'quick');
    pending = null;
    onPrepared?.();
  }

  async function keepDraft() {
    const trigger = pending?.trigger;
    pending = null;
    await tick();
    trigger?.focus();
  }
</script>

<section class="project-drift" aria-labelledby="drift-title">
  <header class="drift-head">
    {#if onBack}
      <button type="button" class="back-button" onclick={onBack}>
        Volver a {project.name}
      </button>
    {/if}
    <h1 id="drift-title" tabindex="-1">Especificaciones de {project.name}</h1>
    <p>
      Compara lo que dicen las especificaciones con el código de la rama
      {project.config.baseBranch}. Un agente lee el proyecto; no cambia nada.
    </p>
    <p class="hint">
      Usa el modelo que revisa ({choiceText(project.models.reviewer)}, {CLI_NAMES[
        project.models.reviewer.cli
      ]}). Gasta bastante cuota: una llamada por capacidad, y cada una
      recorre el proyecto.
    </p>
  </header>

  {#if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void load(project.id)}>
        Reintentar
      </button>
    </div>
  {/if}

  {#if !drift}
    {#if !loadError}
      <p class="notice" role="status">Cargando especificaciones…</p>
    {/if}
  {:else}
    <div class="drift-actions">
      <div class="progress" role="status">
        {#if working}
          Comprobando…{#if drift.total > 0}
            {' '}{integer(drift.done)} de {integer(drift.total)}{/if}
        {/if}
      </div>
      {#if working}
        <button
          type="button"
          bind:this={cancelButton}
          disabled={cancelling}
          onclick={() => void cancel()}
        >
          Cancelar
        </button>
      {:else}
        <button
          type="button"
          class="primary"
          bind:this={startButton}
          disabled={starting}
          onclick={() => void start()}
        >
          {report ? 'Comprobar otra vez' : 'Comprobar'}
        </button>
      {/if}
    </div>

    {#if actionError}
      <p class="notice error" role="alert">{actionError}</p>
    {/if}
    {#if drift.lastError && drift.lastError !== actionError}
      <p class="notice error" role="alert">{drift.lastError}</p>
    {/if}

    {#if report}
      <p class="muted">
        Comprobado {relativeTime(report.createdAt)} en el commit
        <code>{report.commit.slice(0, 7)}</code>
      </p>
      {#if drift.stale}
        <p class="notice warning">La rama ha cambiado desde entonces.</p>
      {/if}
      <p class="summary">{summary}</p>
      {#if noDifferences}
        <p class="hint">
          No es una garantía: los tests siguen siendo la prueba.
        </p>
      {/if}

      {#each different as capability (capability.name)}
        <section class="capability" aria-label={capability.name}>
          <h2>{capability.name}</h2>
          <ul class="differences">
            {#each byPriority(capability) as difference, index (index)}
              <li class="difference">
                <p class="difference-meta">
                  <span class="priority {difference.priority}">
                    {PRIORITY_LABELS[difference.priority]}
                  </span>
                  <span>{KIND_LABELS[difference.kind]}</span>
                </p>
                <h3>{difference.requirement}</h3>
                <p>{difference.summary}</p>
                {#if difference.evidence.length > 0}
                  <details>
                    <summary>Ver en el código</summary>
                    {#each difference.evidence as evidence, position (position)}
                      <p class="evidence-path">
                        <code>{evidence.path}</code>
                      </p>
                      <pre>{evidence.quote}</pre>
                    {/each}
                  </details>
                {/if}
                <div class="difference-actions">
                  {#each actions(difference) as action (action)}
                    <button
                      type="button"
                      onclick={(event) =>
                        prepare(
                          capability.name,
                          difference,
                          action,
                          event.currentTarget,
                        )}
                    >
                      {ACTION_LABELS[action]}{action === difference.action
                        ? ' (recomendado)'
                        : ''}
                    </button>
                  {/each}
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/each}

      {#if failed.length > 0}
        <section class="capability" aria-labelledby="drift-failed-title">
          <h2 id="drift-failed-title">No se han podido comprobar</h2>
          <ul class="failed">
            {#each failed as capability (capability.name)}
              <li><strong>{capability.name}</strong>: {capability.error}</li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if matching.length > 0}
        <p class="names">Coinciden: {names(matching)}</p>
      {/if}
      {#if empty.length > 0}
        <p class="names">Sin requisitos: {names(empty)}</p>
      {/if}

      <p class="hint spend">Gasto de la comprobación: {spend}</p>
    {:else if !working && !drift.lastError}
      <p class="muted">Todavía no se ha comprobado.</p>
    {/if}
  {/if}
</section>

<ConfirmDialog
  open={pending !== null}
  title="¿Reemplazar la petición sin enviar?"
  confirmLabel="Reemplazar"
  onConfirm={() => {
    if (pending) write(pending);
  }}
  onCancel={() => void keepDraft()}
>
  <p>
    Este proyecto tiene una petición a medias. Si la reemplazas, se perderá ese
    texto.
  </p>
</ConfirmDialog>

<style>
  .project-drift {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
    overflow-wrap: anywhere;
  }

  .drift-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    max-width: 72ch;
    margin-bottom: 14px;
  }

  .drift-head h1,
  .drift-head p {
    margin: 0;
  }

  .drift-head h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .back-button {
    max-width: 100%;
    text-align: left;
  }

  .drift-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-bottom: 14px;
  }

  .progress:empty {
    display: none;
  }

  .summary {
    font-weight: 600;
  }

  .capability {
    min-width: 0;
    max-width: 72ch;
    margin-top: 22px;
  }

  h2 {
    margin: 0 0 6px;
    font-size: 14px;
    font-weight: 600;
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  .differences {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .difference {
    padding: 10px 0;
    border-top: 1px solid var(--linea);
  }

  .difference p {
    margin: 4px 0;
  }

  .difference-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 10px;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .priority {
    font-weight: 600;
  }

  .priority.high {
    color: var(--ojo);
  }

  code,
  pre {
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  pre {
    margin: 4px 0 8px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--cod);
    white-space: pre-wrap;
  }

  .difference-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }

  .failed {
    margin: 0;
    padding-left: 1.25rem;
  }

  .names {
    margin: 14px 0 0;
  }

  .spend {
    margin-top: 22px;
  }

  @media (max-width: 560px) {
    .project-drift {
      padding: 16px 14px 20px;
    }
  }
</style>
