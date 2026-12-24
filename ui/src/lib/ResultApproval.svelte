<script module lang="ts">
  let nextResultId = 0;
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { ApprovalView, ChangedFile } from './api';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';
  import DiffView from './DiffView.svelte';
  import ReproductionEvidence from './ReproductionEvidence.svelte';
  import Reviews, { latestBlockingFindings } from './Reviews.svelte';

  type Props = {
    view: ApprovalView;
    busy?: boolean;
    onApprove: () => Promise<boolean> | boolean | void;
    onRequestChanges: (
      scope: 'code' | 'spec',
      comment: string,
    ) => Promise<boolean> | boolean | void;
  };

  let { view, busy = false, onApprove, onRequestChanges }: Props = $props();

  const CODE_FIELD = 'comment:adjustCode';
  const SPEC_FIELD = 'comment:changeSpec';
  const uid = `result-approval-${++nextResultId}`;

  const initialRunId = untrack(() => view.run.id);
  let currentRunId = $state(initialRunId);
  let codeComment = $state(getRunDraft(initialRunId, CODE_FIELD));
  let specComment = $state(getRunDraft(initialRunId, SPEC_FIELD));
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
        codeComment = getRunDraft(id, CODE_FIELD);
        specComment = getRunDraft(id, SPEC_FIELD);
        sending = false;
      }
    });
  });

  const run = $derived(view.run);
  const result = $derived(run.result);
  const files = $derived(result?.files ?? []);
  const checks = $derived(result?.checks ?? []);
  const modifiedTests = $derived(result?.modifiedTests ?? []);
  const extendedTests = $derived(result?.extendedTests ?? []);
  const reproduction = $derived(run.reproduction ?? null);
  const reproductionChanged = $derived(result?.reproductionChanged ?? false);
  const noReproductionReason = $derived(
    run.change?.noReproductionReason ?? '',
  );
  const binaryFiles = $derived(files.filter((file) => file.binary));
  const blocking = $derived(latestBlockingFindings(run.diffReviews));
  const unverified = $derived(checks.length === 0);
  const disabled = $derived(busy || sending);

  const STATUS_LABELS: Record<ChangedFile['status'], string> = {
    added: 'añadido',
    modified: 'modificado',
    deleted: 'eliminado',
    renamed: 'renombrado',
  };

  function updateCodeComment(value: string) {
    codeComment = value;
    setRunDraft(view.run.id, CODE_FIELD, value);
  }

  function updateSpecComment(value: string) {
    specComment = value;
    setRunDraft(view.run.id, SPEC_FIELD, value);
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

  async function sendComment(scope: 'code' | 'spec') {
    if (disabled) return;
    const field = scope === 'code' ? CODE_FIELD : SPEC_FIELD;
    const text = scope === 'code' ? codeComment : specComment;
    const trimmed = text.trim();
    if (trimmed === '') return;
    const sentRunId = view.run.id;
    sending = true;
    let ok = false;
    try {
      const response = await onRequestChanges(scope, trimmed);
      ok = response !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, field);
      if (!destroyed && view.run.id === sentRunId) {
        if (scope === 'code' && codeComment === text) codeComment = '';
        if (scope === 'spec' && specComment === text) specComment = '';
      }
    }
  }
</script>

<section class="approval result-approval" aria-label="Resultado">
  <h2>Resultado</h2>
  {#if run.change}
    <p class="muted">Cambio: {run.change.title}</p>
  {/if}

  <section aria-labelledby={`${uid}-files`}>
    <h4 id={`${uid}-files`}>Archivos cambiados</h4>
    {#if files.length === 0}
      <p class="muted">Sin archivos cambiados.</p>
    {:else}
      <ul class="files">
        {#each files as file, index (index)}
          <li class="file-item">
            <span class="file-path">
              {#if file.status === 'renamed' && file.oldPath}
                {file.oldPath} → {file.path}
              {:else}
                {file.path}
              {/if}
            </span>
            <span class="file-status">
              ({STATUS_LABELS[file.status] ?? file.status})
            </span>
            {#if file.onlyAdditions}
              <span class="muted"> · solo añade líneas</span>
            {/if}
            {#if file.binary}
              <span class="binary-tag">
                · binario: el contenido no se puede mostrar
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if extendedTests.length > 0}
    <p class="hint extended-tests">
      Tests existentes ampliados con líneas añadidas:
      {extendedTests.join(', ')}
    </p>
  {/if}

  <section aria-labelledby={`${uid}-checks`}>
    <h4 id={`${uid}-checks`}>Comprobaciones</h4>
    {#if !result}
      <p class="notice warning">La ejecución no tiene resumen de resultado.</p>
    {:else if checks.length === 0}
      <p class="muted">Sin comprobaciones.</p>
    {:else}
      <ul class="checks">
        {#each checks as check, index (index)}
          <li
            class="check"
            class:failed={!check.passed}
            class:failed-before={check.failedBefore}
          >
            <p class="check-line">
              <strong>{check.name}</strong>:
              <span class="check-state">
                {check.passed ? 'Correcta' : 'Fallida'}
              </span>
              <span class="muted"> · {check.durationMs} ms</span>
              {#if check.failedBefore}
                <span class="failed-before-tag">
                  · Ya fallaba antes de la ejecución
                </span>
              {/if}
              {#if check.timedOut}
                <span class="muted"> · agotó el tiempo</span>
              {/if}
            </p>
            {#if !check.passed}
              {#if check.outputTail.trim() !== ''}
                <pre class="check-output">{check.outputTail}</pre>
              {:else}
                <p class="hint">Sin salida.</p>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if reproduction}
    <ReproductionEvidence
      {reproduction}
      resultChecks={checks}
      {reproductionChanged}
      headingLevel={4}
    />
  {/if}

  <Reviews reviews={run.diffReviews} title="Revisión del resultado" />

  <section aria-labelledby={`${uid}-diff`}>
    <h4 id={`${uid}-diff`}>Diff completo</h4>
    {#if view.patch === null}
      <p class="hint">No hay diff disponible.</p>
    {:else}
      <DiffView patch={view.patch} />
    {/if}
  </section>

  <div class="approval-actions" aria-label="Decisiones del resultado">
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

    {#if modifiedTests.length > 0}
      <div class="notice warning modified-tests" role="status">
        <p>Tests existentes modificados: revísalos antes de aprobar.</p>
        <ul>
          {#each modifiedTests as testPath, index (index)}
            <li>{testPath}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if binaryFiles.length > 0}
      <div class="notice warning binary-warning" role="status">
        <p>
          Hay {binaryFiles.length}
          {binaryFiles.length === 1
            ? 'archivo binario'
            : 'archivos binarios'}:
          su contenido no se puede mostrar.
        </p>
        <ul>
          {#each binaryFiles as file, index (index)}
            <li>{file.path}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if unverified}
      <p class="notice warning unverified" role="status">
        Este resultado no se ha verificado
      </p>
    {/if}

    {#if !reproduction && noReproductionReason.trim() !== ''}
      <p class="notice warning no-reproduction" role="status">
        No hay un test que demuestre el arreglo: {noReproductionReason}
      </p>
    {/if}

    <p class="hint approve-explanation">
      Al aprobar se crea la rama harness/{run.id} en el repositorio. No se hace
      push ni merge ni cambia la rama activa.
    </p>

    <div class="action-row">
      <button
        type="button"
        class="primary"
        onclick={() => void approve()}
        disabled={disabled}
      >
        Aprobar y crear la rama
      </button>
    </div>

    <div class="comment-action">
      <div class="field">
        <label for={`${uid}-code-comment`}>
          Comentario para ajustar el código
        </label>
        <textarea
          id={`${uid}-code-comment`}
          bind:value={codeComment}
          oninput={(event) => updateCodeComment(event.currentTarget.value)}
        ></textarea>
      </div>
      <button
        type="button"
        onclick={() => void sendComment('code')}
        disabled={disabled || codeComment.trim() === ''}
      >
        Ajustar el código
      </button>
    </div>

    <div class="comment-action">
      <div class="field">
        <label for={`${uid}-spec-comment`}>
          Comentario para cambiar lo especificado
        </label>
        <textarea
          id={`${uid}-spec-comment`}
          bind:value={specComment}
          oninput={(event) => updateSpecComment(event.currentTarget.value)}
        ></textarea>
      </div>
      <button
        type="button"
        onclick={() => void sendComment('spec')}
        disabled={disabled || specComment.trim() === ''}
      >
        Cambiar lo especificado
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
  h4 {
    margin: 0;
  }

  h4 {
    margin-bottom: 0.4rem;
  }

  .files,
  .checks {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .file-item,
  .check-line {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .file-path {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-weight: 600;
  }

  .file-status,
  .binary-tag {
    color: var(--muted);
  }

  .file-item .binary-tag {
    color: var(--problem);
  }

  .check {
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  .check.failed {
    border-color: var(--error);
  }

  .check.failed .check-state {
    color: var(--error);
    font-weight: 700;
  }

  .check.failed-before .failed-before-tag {
    color: var(--problem);
    font-weight: 600;
  }

  .check-output {
    margin: 0.5rem 0 0;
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

  .approval-actions {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    min-width: 0;
    padding-top: 0.5rem;
    border-top: 1px solid var(--border);
  }

  .blocking-warning p,
  .modified-tests p,
  .binary-warning p,
  .unverified,
  .no-reproduction {
    margin: 0;
  }

  .approve-explanation {
    margin: 0;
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
</style>
