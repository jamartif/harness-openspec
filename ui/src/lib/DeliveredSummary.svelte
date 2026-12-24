<script lang="ts">
  import type { CallRecord, ChangedFile, Role, Run } from './api';
  import { cost, duration } from './format';
  import ReproductionEvidence from './ReproductionEvidence.svelte';

  type Props = {
    run: Run;
    commandsText: string;
    copyMessage?: string | null;
    copyError?: string | null;
    onCopy: () => void;
  };

  let {
    run,
    commandsText,
    copyMessage = null,
    copyError = null,
    onCopy,
  }: Props = $props();

  const ROLE_LABELS: Record<Role, string> = {
    drafter: 'Redactar',
    reviewer: 'Revisar',
    implementer: 'Implementar',
  };

  const FILE_STATUS_LABELS: Record<ChangedFile['status'], string> = {
    added: 'añadido',
    modified: 'modificado',
    deleted: 'eliminado',
    renamed: 'renombrado',
  };

  const calls = $derived(run.calls ?? []);
  const files = $derived(run.result?.files ?? []);
  const reproduction = $derived(run.reproduction ?? null);

  function formatNumber(value: number | null | undefined): string {
    return typeof value === 'number' ? String(value) : 'desconocido';
  }

  function totalCostText(list: CallRecord[]): string {
    const unknown = list.filter(
      (call) => typeof call.usage?.costUsd !== 'number',
    ).length;
    const known = list.filter(
      (call): call is CallRecord & { usage: { costUsd: number } } =>
        typeof call.usage?.costUsd === 'number',
    );
    const total = known.reduce(
      (sum, call) => sum + call.usage.costUsd,
      0,
    );
    const totalText = known.length > 0 ? cost(total) : 'desconocido';
    const noun = unknown === 1 ? 'llamada' : 'llamadas';
    return `Coste total: ${totalText} (${unknown} ${noun} sin coste informado)`;
  }
</script>

<section class="delivered-summary" aria-labelledby="delivered-title">
  <h2 id="delivered-title">La rama está en tu repositorio</h2>
  <p class="branch-line">
    Rama entregada: <code>harness/{run.id}</code>
  </p>
  <p class="branch-note">
    La rama activa y los archivos del repositorio no han cambiado. No se hace
    push ni merge.
  </p>

  <section class="delivery-section" aria-labelledby="delivery-commands-title">
    <h3 id="delivery-commands-title">Órdenes para verla y compararla</h3>
    <pre class="commands">{commandsText}</pre>
    <div class="copy-row">
      <button type="button" onclick={() => onCopy()}>Copiar</button>
      {#if copyMessage}
        <span class="copy-message" role="status">{copyMessage}</span>
      {/if}
      {#if copyError}
        <span class="copy-error" role="alert">{copyError}</span>
      {/if}
    </div>
  </section>

  {#if reproduction}
    <ReproductionEvidence
      {reproduction}
      resultChecks={run.result?.checks ?? []}
      reproductionChanged={run.result?.reproductionChanged ?? false}
      headingLevel={3}
    />
  {/if}

  <section class="delivery-section" aria-labelledby="delivery-changes-title">
    <h3 id="delivery-changes-title">Qué ha cambiado</h3>
    {#if files.length === 0}
      <p class="muted">Sin archivos cambiados.</p>
    {:else}
      <ul class="delivery-files">
        {#each files as file, index (index)}
          <li>
            {#if file.status === 'renamed' && file.oldPath}
              <code>{file.path}</code> (renombrado desde {file.oldPath})
            {:else}
              <code>{file.path}</code>
            {/if}
            ({FILE_STATUS_LABELS[file.status] ?? file.status})
            {#if file.binary}
              <span class="binary-note">binario: el contenido no se puede mostrar</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="delivery-section" aria-labelledby="delivery-usage-title">
    <h3 id="delivery-usage-title">Uso</h3>
    {#if calls.length === 0}
      <p class="muted">Sin llamadas a agentes.</p>
    {:else}
      <div class="table-wrap">
        <table class="usage-table">
          <thead>
            <tr>
              <th scope="col">Función</th>
              <th scope="col">CLI</th>
              <th scope="col">Modelo</th>
              <th scope="col">Duración</th>
              <th scope="col">Entrada</th>
              <th scope="col">Salida</th>
              <th scope="col">Coste</th>
              <th scope="col">Estado</th>
            </tr>
          </thead>
          <tbody>
            {#each calls as call, index (index)}
              <tr>
                <th scope="row">{ROLE_LABELS[call.role] ?? call.role}</th>
                <td>{call.choice.cli}</td>
                <td><code>{call.choice.model}</code></td>
                <td>{duration(call.durationMs)}</td>
                <td>{formatNumber(call.usage?.inputTokens)}</td>
                <td>{formatNumber(call.usage?.outputTokens)}</td>
                <td>{cost(call.usage?.costUsd)}</td>
                <td>{call.ok ? 'Correcta' : 'No terminada'}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="total-cost">{totalCostText(calls)}</p>
    {/if}
  </section>
</section>

<style>
  .delivered-summary {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
  }

  h3 {
    margin: 0 0 6px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
  }

  .branch-line,
  .branch-note {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .branch-note {
    color: var(--tenue);
  }

  code {
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--cod);
    overflow-wrap: anywhere;
  }

  .delivery-section {
    min-width: 0;
  }

  .commands {
    max-width: 100%;
    margin: 0 0 8px;
    padding: 12px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .copy-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .copy-message {
    color: var(--tenue);
  }

  .copy-error {
    color: var(--ojo);
    overflow-wrap: anywhere;
  }

  .delivery-files {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding-left: 1.25em;
  }

  .delivery-files li {
    overflow-wrap: anywhere;
  }

  .binary-note {
    color: var(--ojo);
  }

  .table-wrap {
    max-width: 100%;
    overflow-x: auto;
  }

  .usage-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  .usage-table th,
  .usage-table td {
    padding: 6px 8px;
    border-top: 1px solid var(--linea);
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  .usage-table thead th {
    border-top: 0;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .usage-table tbody th {
    font-weight: 600;
  }

  .total-cost {
    margin: 8px 0 0;
    font-weight: 600;
  }
</style>
