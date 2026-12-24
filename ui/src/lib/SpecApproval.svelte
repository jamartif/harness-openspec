<script module lang="ts">
  let nextApprovalId = 0;
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { ApprovalView } from './api';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';
  import Reviews, { latestBlockingFindings } from './Reviews.svelte';

  type Props = {
    view: ApprovalView;
    busy?: boolean;
    onApprove: () => Promise<boolean> | boolean | void;
    onRequestChanges: (
      comment: string,
    ) => Promise<boolean> | boolean | void;
    onOpenProjectSettings?: () => void;
  };

  let {
    view,
    busy = false,
    onApprove,
    onRequestChanges,
    onOpenProjectSettings,
  }: Props = $props();

  const COMMENT_FIELD = 'comment:requestChanges';
  const uid = `spec-approval-${++nextApprovalId}`;

  const initialRunId = untrack(() => view.run.id);
  let currentRunId = $state(initialRunId);
  let comment = $state(getRunDraft(initialRunId, COMMENT_FIELD));
  let sending = $state(false);
  let destroyed = false;

  onDestroy(() => {
    destroyed = true;
  });

  $effect(() => {
    const id = view.run.id;
    untrack(() => {
      if (id !== currentRunId) {
        currentRunId = id;
        comment = getRunDraft(id, COMMENT_FIELD);
        sending = false;
      }
    });
  });

  const change = $derived(view.run.change);
  const diagnosis = $derived(change?.diagnosis ?? null);
  const noReproductionReason = $derived(change?.noReproductionReason ?? '');
  const failingBaseline = $derived(
    (view.run.baseline ?? []).filter((check) => !check.passed),
  );
  const blocking = $derived(latestBlockingFindings(view.run.specReviews));
  const disabled = $derived(busy || sending);

  function updateComment(value: string) {
    comment = value;
    setRunDraft(view.run.id, COMMENT_FIELD, value);
  }

  async function approve() {
    if (disabled) return;
    sending = true;
    try {
      await onApprove();
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed) sending = false;
    }
  }

  async function sendComment() {
    if (disabled) return;
    const trimmed = comment.trim();
    if (trimmed === '') return;
    const sentRunId = view.run.id;
    const sentText = comment;
    sending = true;
    let ok = false;
    try {
      const result = await onRequestChanges(trimmed);
      ok = result !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, COMMENT_FIELD);
      if (!destroyed && view.run.id === sentRunId && comment === sentText) {
        comment = '';
      }
    }
  }
</script>

<section class="approval spec-approval" aria-label="Propuesta">
  <h2>Propuesta</h2>

  {#if change}
    <p class="muted change-id">Cambio: {change.id}</p>
    <h3 class="change-title">{change.title}</h3>

    {#if diagnosis}
      <section class="diagnosis" aria-labelledby={`${uid}-diagnosis`}>
        <h4 id={`${uid}-diagnosis`}>Diagnóstico</h4>
        <dl>
          <div class="diagnosis-row">
            <dt>Se espera</dt>
            <dd>{diagnosis.expected}</dd>
          </div>
          <div class="diagnosis-row">
            <dt>Ocurre</dt>
            <dd>{diagnosis.observed}</dd>
          </div>
          <div class="diagnosis-row">
            <dt>Causa</dt>
            <dd>{diagnosis.cause}</dd>
          </div>
        </dl>
      </section>
    {/if}

    <section
      class="notice open-questions"
      class:warning={change.openQuestions.length > 0}
      aria-labelledby={`${uid}-questions`}
    >
      <h4 id={`${uid}-questions`}>Dudas abiertas</h4>
      {#if change.openQuestions.length === 0}
        <p class="muted">Ninguna.</p>
      {:else}
        <ul>
          {#each change.openQuestions as question, index (index)}
            <li>{question}</li>
          {/each}
        </ul>
      {/if}
    </section>

    <section aria-labelledby={`${uid}-tasks`}>
      <h4 id={`${uid}-tasks`}>Tareas</h4>
      {#if change.tasks.length === 0}
        <p class="muted">No hay tareas.</p>
      {:else}
        <ol class="tasks">
          {#each change.tasks as task, index (index)}
            <li class="task">
              <h5>{task.title}</h5>
              {#if task.files.length > 0}
                <p class="task-files">
                  <span class="label">Archivos:</span>
                  {task.files.join(', ')}
                </p>
              {/if}
              <p class="pre-wrap task-instructions">{task.instructions}</p>
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  {:else}
    <p class="notice warning" role="status">
      La propuesta no tiene datos guardados.
    </p>
  {/if}

  <section aria-labelledby={`${uid}-documents`}>
    <h4 id={`${uid}-documents`}>Documentos</h4>
    {#if view.documents.length === 0}
      <p class="muted">No hay documentos.</p>
    {:else}
      {#each view.documents as document (document.path)}
        <article class="document">
          <h5>{document.path}</h5>
          <pre class="document-content">{document.content}</pre>
        </article>
      {/each}
    {/if}
  </section>

  <Reviews
    reviews={view.run.specReviews}
    title="Revisión de la propuesta"
  />

  <div class="approval-actions" aria-label="Decisiones de la propuesta">
    {#if blocking.length > 0}
      <div class="notice warning blocking-warning" role="status">
        <p>
          Hay {blocking.length}
          {blocking.length === 1
            ? 'hallazgo bloqueante sin resolver'
            : 'hallazgos bloqueantes sin resolver'}
          en la última revisión.
        </p>
        <ul>
          {#each blocking as finding, index (index)}
            <li>{finding.problem}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if failingBaseline.length > 0}
      <div class="notice warning baseline-warning" role="status">
        <p>
          Estas comprobaciones ya fallaban antes de empezar, así que no
          detectarán errores nuevos. Si el comando está mal, corrígelo en la
          configuración, descarta esta ejecución y pídelo de nuevo.
        </p>
        <ul class="baseline-checks">
          {#each failingBaseline as check, index (index)}
            <li>
              <details class="output-details">
                <summary>{check.name}</summary>
                {#if (check.outputTail ?? '').trim() !== ''}
                  <pre class="check-output">{check.outputTail}</pre>
                {:else}
                  <p class="hint">Sin salida.</p>
                {/if}
              </details>
            </li>
          {/each}
        </ul>
        <button
          type="button"
          onclick={() => onOpenProjectSettings?.()}
        >
          Abrir configuración del proyecto
        </button>
      </div>
    {/if}

    {#if noReproductionReason.trim() !== ''}
      <p class="notice warning no-reproduction" role="status">
        No hay un test que demuestre el arreglo: {noReproductionReason}
      </p>
    {/if}

    <div class="action-row">
      <button
        type="button"
        class="primary"
        onclick={() => void approve()}
        disabled={disabled}
      >
        Aprobar
      </button>
    </div>

    <div class="comment-action">
      <div class="field">
        <label for={`${uid}-comment`}>Comentario para pedir cambios</label>
        <textarea
          id={`${uid}-comment`}
          bind:value={comment}
          oninput={(event) => updateComment(event.currentTarget.value)}
        ></textarea>
      </div>
      <button
        type="button"
        onclick={() => void sendComment()}
        disabled={disabled || comment.trim() === ''}
      >
        Pedir cambios
      </button>
    </div>
  </div>
</section>

<style>
  .approval {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  h2,
  h3,
  h4,
  h5 {
    margin: 0;
  }

  .change-title {
    overflow-wrap: anywhere;
  }

  .diagnosis {
    min-width: 0;
  }

  .diagnosis dl {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0;
  }

  .diagnosis-row {
    min-width: 0;
  }

  .diagnosis dt {
    font-weight: 600;
  }

  .diagnosis dd {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .change-id,
  .task-files,
  .task-instructions {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .pre-wrap {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .tasks {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    margin: 0.5rem 0 0;
    padding-left: 1.25rem;
  }

  .task {
    min-width: 0;
  }

  .task h5 {
    font-size: 1rem;
    overflow-wrap: anywhere;
  }

  .task-files,
  .task-instructions {
    margin-top: 0.25rem;
  }

  .task-files,
  .task-instructions {
    white-space: pre-wrap;
  }

  .document {
    margin-top: 0.75rem;
    min-width: 0;
  }

  .document h5 {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.95rem;
    overflow-wrap: anywhere;
  }

  .document-content {
    margin: 0.35rem 0 0;
    padding: 0.75rem;
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .approval-actions {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    min-width: 0;
    padding-top: 0.5rem;
    border-top: 1px solid var(--border);
  }

  .blocking-warning p,
  .baseline-warning p,
  .no-reproduction {
    margin: 0;
  }

  .baseline-warning {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.6rem;
    min-width: 0;
    margin: 0;
  }

  .baseline-checks {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .baseline-checks li {
    min-width: 0;
  }

  .output-details {
    min-width: 0;
  }

  .output-details summary {
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .check-output {
    margin: 0.4rem 0 0;
    padding: 0.6rem;
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .action-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .comment-action {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.6rem;
    min-width: 0;
  }

  .comment-action .field {
    width: 100%;
  }

  .label {
    font-weight: 600;
  }
</style>
