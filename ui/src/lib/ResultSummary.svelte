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
  import type { ApprovalView } from './api';
  import FileList from './FileList.svelte';
  import Markdown from './Markdown.svelte';
  import ReproductionEvidence from './ReproductionEvidence.svelte';
  import SpecChanges from './SpecChanges.svelte';
  import { latestFindings } from './Reviews.svelte';
  import { diffFileStatsByPath, parseDiff } from './diff';

  type Props = {
    view: ApprovalView;
    onOpenFile?: (path: string) => void;
  };

  let { view, onOpenFile }: Props = $props();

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
  // Sin tareas solo se llega al resultado si se corrigen especificaciones.
  const specsOnly = $derived(
    result !== null && change !== null && change.tasks.length === 0,
  );
  const showSentence = $derived(totalChecks > 0 || hasReviews || specsOnly);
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
        {#if specsOnly}
          <span class="sentence-part">
            Solo cambian las especificaciones; el código queda igual.
          </span>
        {/if}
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

  <SpecChanges specChanges={view.specChanges} />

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
      <FileList {files} {stats} onOpen={onOpenFile} />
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
    padding: 1px 3px;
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

  .extended-tests {
    margin: 8px 0 0;
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
