<script module lang="ts">
  import type { Task } from './api';

  /**
   * El motor añade estas dos tareas después de aprobar: «Ajuste pedido» al
   * pedir cambios sobre el código y «Corregir la revisión» cuando la revisión
   * del diff tiene bloqueantes. No hay otro campo que las distinga.
   */
  export const ADJUSTMENT_TASK_TITLES = [
    'Ajuste pedido',
    'Corregir la revisión',
  ] as const;

  export function postApprovalAdjustments(tasks: Task[]): Task[] {
    return tasks.filter((task) =>
      (ADJUSTMENT_TASK_TITLES as readonly string[]).includes(task.title),
    );
  }
</script>

<script lang="ts">
  import type { ApprovalView, ChangedFile } from './api';
  import Markdown from './Markdown.svelte';
  import ReproductionEvidence from './ReproductionEvidence.svelte';
  import { latestFindings } from './Reviews.svelte';
  import { diffFileStatsByPath, parseDiff } from './diff';

  type Props = {
    view: ApprovalView;
    onOpenFile?: (path: string) => void;
  };

  let { view, onOpenFile }: Props = $props();

  const STATUS_LABELS: Record<ChangedFile['status'], string> = {
    added: 'añadido',
    modified: 'modificado',
    deleted: 'eliminado',
    renamed: 'renombrado',
  };

  const run = $derived(view.run);
  const result = $derived(run.result);
  const change = $derived(run.change);
  const files = $derived(result?.files ?? []);
  const checks = $derived(result?.checks ?? []);
  const extendedTests = $derived(result?.extendedTests ?? []);
  const reproduction = $derived(run.reproduction ?? null);
  const reproductionChanged = $derived(
    result?.reproductionChanged ?? false,
  );
  const overview = $derived.by(() => {
    const value = change?.overview;
    if (
      !value ||
      typeof value.why !== 'string' ||
      typeof value.what !== 'string' ||
      value.what.trim() === ''
    ) {
      return null;
    }
    return value;
  });
  const adjustments = $derived(
    postApprovalAdjustments(change?.tasks ?? []),
  );

  const stats = $derived.by(() => {
    if (!view.patch) return new Map();
    return diffFileStatsByPath(parseDiff(view.patch).files);
  });

  const passedCount = $derived(checks.filter((check) => check.passed).length);
  const totalChecks = $derived(checks.length);
  const failedBeforeChecks = $derived(
    checks.filter((check) => check.failedBefore && !check.passed),
  );
  const hasReviews = $derived(run.diffReviews.length > 0);
  const reviewFindings = $derived(latestFindings(run.diffReviews));
  const blockingCount = $derived(
    reviewFindings.filter((finding) => finding.blocking).length,
  );
  const showSentence = $derived(totalChecks > 0 || hasReviews);
  const checksSentence = $derived(
    totalChecks > 0
      ? totalChecks === 1
        ? `${passedCount === 1 ? 'Pasa' : 'No pasa'} la única comprobación.`
        : passedCount === totalChecks
          ? `Pasan las ${totalChecks} comprobaciones.`
          : passedCount === 0
            ? `No pasa ninguna de las ${totalChecks} comprobaciones.`
            : `${passedCount === 1 ? 'Pasa' : 'Pasan'} ${passedCount} de las ${totalChecks} comprobaciones.`
      : '',
  );
  const reviewSentence = $derived.by(() => {
    if (!hasReviews) return '';
    if (reviewFindings.length === 0) {
      return 'La revisión no ha encontrado problemas.';
    }
    if (reviewFindings.length === 1) {
      return blockingCount === 1
        ? 'La revisión ha encontrado un problema bloqueante.'
        : 'La revisión ha encontrado un problema menor.';
    }
    const blockingText =
      blockingCount === 0
        ? 'ninguno bloqueante'
        : `${blockingCount} de ellos ${
            blockingCount === 1 ? 'bloqueante' : 'bloqueantes'
          }`;
    return `La revisión ha encontrado ${reviewFindings.length} problemas, ${blockingText}.`;
  });

  function statFor(file: ChangedFile) {
    return (
      stats.get(file.path) ??
      (file.oldPath ? stats.get(file.oldPath) : undefined)
    );
  }
</script>

<div class="result-summary">
  {#if reproduction}
    <ReproductionEvidence
      {reproduction}
      resultChecks={checks}
      {reproductionChanged}
    />
  {/if}

  {#if showSentence}
    <div class="prose">
      <p class="summary-sentence">
        {#if checksSentence}
          <span class="sentence-part">{checksSentence}</span>
        {/if}
        {#each failedBeforeChecks as check, index (index)}
          <span class="sentence-part">
            <code>{check.name}</code> ya fallaba antes de empezar.
          </span>
        {/each}
        {#if reviewSentence}
          <span class="sentence-part">{reviewSentence}</span>
        {/if}
      </p>
    </div>
  {/if}

  {#if overview}
    <section class="summary-section">
      <h2>Qué se aprobó</h2>
      <Markdown source={overview.what} />
    </section>
  {/if}

  {#if adjustments.length > 0}
    <section class="summary-section">
      <h2>Ajustes posteriores</h2>
      <ul class="adjustments">
        {#each adjustments as task, index (index)}
          <li><Markdown source={task.title} /></li>
        {/each}
      </ul>
    </section>
  {/if}

  <section class="summary-section" aria-labelledby="result-files-title">
    <h2 id="result-files-title">Archivos cambiados</h2>
    {#if !result}
      <p class="notice warning">La ejecución no tiene resumen de resultado.</p>
    {:else if files.length === 0}
      <p class="muted">Sin archivos cambiados.</p>
    {:else}
      <ul class="file-list">
        {#each files as file, index (index)}
          {@const stat = statFor(file)}
          <li>
            <button
              type="button"
              class="file-row"
              onclick={() => onOpenFile?.(file.path)}
            >
              <code class="file-path">{file.path}</code>
              {#if file.status === 'renamed' && file.oldPath}
                <span class="file-status">
                  renombrado desde {file.oldPath}
                </span>
              {:else if file.status !== 'modified'}
                <span class="file-status">
                  {STATUS_LABELS[file.status] ?? file.status}
                </span>
              {/if}
              {#if file.onlyAdditions}
                <span class="file-note">solo añade líneas</span>
              {/if}
              {#if file.binary}
                <span class="file-note">binario</span>
              {/if}
              {#if stat && stat.addedLines > 0}
                <span class="line-count mas">+{stat.addedLines}</span>
              {/if}
              {#if stat && stat.removedLines > 0}
                <span class="line-count menos">−{stat.removedLines}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if extendedTests.length > 0}
      <p class="muted extended-tests">
        Tests existentes ampliados: {extendedTests.join(', ')}
      </p>
    {/if}
  </section>
</div>

<style>
  .result-summary {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  .prose {
    max-width: 62ch;
    font: 15.5px/1.6 ui-serif, 'New York', Georgia, serif;
    overflow-wrap: anywhere;
  }

  .summary-sentence {
    margin: 0;
  }

  .sentence-part + .sentence-part::before {
    content: ' ';
  }

  .summary-sentence code {
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--cod);
    overflow-wrap: anywhere;
  }

  .summary-section {
    min-width: 0;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
    letter-spacing: normal;
  }

  .adjustments {
    margin: 0;
    padding-left: 1.25em;
    min-width: 0;
  }

  .adjustments li {
    min-width: 0;
  }

  .file-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  .file-list li {
    min-width: 0;
    border-top: 1px solid var(--linea);
  }

  .file-list li:first-child {
    border-top: 0;
  }

  .file-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: flex-start;
    gap: 4px 10px;
    width: 100%;
    padding: 7px 0;
    border: 0;
    border-radius: 0;
    background: none;
    color: var(--tinta);
    font: inherit;
    font-weight: 400;
    text-align: left;
  }

  .file-row:hover:not(:disabled) {
    filter: none;
    background: var(--lienzo);
  }

  .file-path {
    flex: 1 1 12rem;
    min-width: 0;
    padding: 0;
    background: none;
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .file-status,
  .file-note {
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .line-count {
    font: 600 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .mas {
    color: var(--mas);
  }

  .menos {
    color: var(--menos);
  }

  .extended-tests {
    margin: 8px 0 0;
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
