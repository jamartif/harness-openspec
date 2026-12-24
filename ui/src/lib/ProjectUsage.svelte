<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import {
    CLI_NAMES,
    projectUsage,
    toAppError,
    type ModelChoice,
    type Project,
    type ProjectUsage,
    type Role,
  } from './api';
  import { cost, duration, integer } from './format';

  type Props = {
    project: Project;
    onBack?: () => void;
  };

  let { project, onBack }: Props = $props();

  const ROLE_LABELS: Record<Role, string> = {
    drafter: 'Redactar',
    reviewer: 'Revisar',
    implementer: 'Implementar',
  };

  let usage = $state<ProjectUsage | null>(null);
  let loadError = $state<string | null>(null);
  let generation = 0;

  async function load(id: string) {
    const current = ++generation;
    usage = null;
    loadError = null;
    try {
      const result = await projectUsage(id);
      if (current === generation) usage = result;
    } catch (error) {
      if (current === generation) loadError = toAppError(error).message;
    }
  }

  const projectId = $derived(project.id);

  $effect(() => {
    const id = projectId;
    untrack(() => void load(id));
  });

  onDestroy(() => {
    generation += 1;
  });

  const report = $derived(usage?.report ?? null);

  function cliName(choice: ModelChoice): string {
    return CLI_NAMES[choice.cli] ?? choice.cli;
  }

  function unreported(count: number): string {
    if (count === 0) return '';
    const noun = count === 1 ? 'llamada' : 'llamadas';
    return ` y ${integer(count)} ${noun} sin informar`;
  }

  function tokensText(
    value: number,
    total: number,
    missing: number,
    calls: number,
  ): string {
    if (total === 0 && missing === calls && missing > 0) return 'desconocido';
    return `${integer(Math.round(value))}${unreported(missing)}`;
  }

  function costText(value: number | null, missing: number): string {
    if (value === null) return 'desconocido';
    return `${cost(value)}${unreported(missing)}`;
  }
</script>

<section class="project-usage" aria-labelledby="usage-title">
  <header class="usage-head">
    {#if onBack}
      <button type="button" class="back-button" onclick={onBack}>
        Volver a {project.name}
      </button>
    {/if}
    <h1 id="usage-title" tabindex="-1">Uso de {project.name}</h1>
    {#if report && report.runs > 0}
      <p class="muted run-count">
        {integer(report.runs)}
        {report.runs === 1 ? 'ejecución' : 'ejecuciones'}
      </p>
    {/if}
  </header>

  {#if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void load(project.id)}>
        Reintentar
      </button>
    </div>
  {:else if !usage || !report}
    <p class="notice" role="status">Cargando uso…</p>
  {:else}
    {#if usage.warnings.length > 0}
      <div class="notice warning" role="status">
        <p>
          Hay ejecuciones que no se han podido leer; pueden ser de otro
          proyecto:
        </p>
        <ul>
          {#each usage.warnings as warning, index (index)}
            <li>{warning}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if report.runs === 0}
      <p class="muted">Todavía no hay ejecuciones que medir.</p>
    {:else}
      {#if report.implementers.length > 0 || report.mixedRuns > 0}
        <section class="usage-section">
          <h2 id="usage-implementers-title">Modelos que implementan</h2>
          {#if report.implementers.length > 0}
            <div class="table-wrap">
              <table aria-labelledby="usage-implementers-title">
                <thead>
                  <tr>
                    <th scope="col">Modelo</th>
                    <th scope="col">Ejecuciones</th>
                    <th scope="col">Entregadas</th>
                    <th scope="col">Tareas</th>
                    <th scope="col">A la primera</th>
                    <th scope="col">Con refuerzo</th>
                    <th scope="col">Bloqueantes</th>
                    <th scope="col">Tokens por tarea</th>
                    <th scope="col">Coste por tarea</th>
                  </tr>
                </thead>
                <tbody>
                  {#each report.implementers as row (`${row.choice.cli}:${row.choice.model}`)}
                    <tr>
                      <th scope="row">
                        <code>{row.choice.model}</code> con {cliName(row.choice)}
                      </th>
                      <td>{integer(row.runs)}</td>
                      <td>{integer(row.delivered)}</td>
                      <td>{integer(row.tasks)}</td>
                      <td>{integer(row.firstTry)} de {integer(row.tasks)}</td>
                      <td>{integer(row.escalated)}</td>
                      <td>{integer(row.blocking)}</td>
                      <td>
                        {row.tasks === 0
                          ? '—'
                          : tokensText(
                              row.tokens / row.tasks,
                              row.tokens,
                              row.callsWithoutTokens,
                              row.calls,
                            )}
                      </td>
                      <td>
                        {row.tasks === 0
                          ? '—'
                          : costText(
                              row.costUsd === null
                                ? null
                                : row.costUsd / row.tasks,
                              row.callsWithoutCost,
                            )}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            <p class="hint">
              Los tokens y el coste incluyen redactar y revisar.
            </p>
          {/if}
          {#if report.mixedRuns > 0}
            <p class="hint">
              {report.mixedRuns === 1
                ? '1 ejecución cambió de modelo a medias y no se compara.'
                : `${integer(report.mixedRuns)} ejecuciones cambiaron de modelo a medias y no se comparan.`}
            </p>
          {/if}
        </section>
      {/if}

      <section class="usage-section">
        <h2 id="usage-models-title">Todos los modelos</h2>
        <div class="table-wrap">
          <table aria-labelledby="usage-models-title">
            <thead>
              <tr>
                <th scope="col">Función</th>
                <th scope="col">Modelo</th>
                <th scope="col">Llamadas</th>
                <th scope="col">No terminadas</th>
                <th scope="col">Entrada</th>
                <th scope="col">Salida</th>
                <th scope="col">Coste</th>
                <th scope="col">Tiempo</th>
              </tr>
            </thead>
            <tbody>
              {#each report.models as row (`${row.role}:${row.choice.cli}:${row.choice.model}`)}
                <tr>
                  <th scope="row">{ROLE_LABELS[row.role] ?? row.role}</th>
                  <td>
                    <code>{row.choice.model}</code> con {cliName(row.choice)}
                  </td>
                  <td>{integer(row.calls)}</td>
                  <td>{integer(row.failed)}</td>
                  <td>
                    {tokensText(
                      row.inputTokens,
                      row.inputTokens,
                      row.callsWithoutTokens,
                      row.calls,
                    )}
                  </td>
                  <td>
                    {tokensText(
                      row.outputTokens,
                      row.outputTokens,
                      row.callsWithoutTokens,
                      row.calls,
                    )}
                  </td>
                  <td>{costText(row.costUsd, row.callsWithoutCost)}</td>
                  <td>{duration(row.durationMs)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {/if}
  {/if}
</section>

<style>
  .project-usage {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
  }

  .usage-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    margin-bottom: 14px;
  }

  .usage-head h1,
  .run-count {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .usage-head h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .back-button {
    max-width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .usage-section {
    min-width: 0;
    margin-bottom: 22px;
  }

  h2 {
    margin: 0 0 6px;
    font-size: 14px;
    font-weight: 600;
  }

  .table-wrap {
    max-width: 100%;
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 6px 8px;
    border-top: 1px solid var(--linea);
    text-align: left;
    vertical-align: top;
  }

  thead th {
    border-top: 0;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  tbody th {
    font-weight: 600;
  }

  code {
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  @media (max-width: 560px) {
    .project-usage {
      padding: 16px 14px 20px;
    }
  }
</style>
