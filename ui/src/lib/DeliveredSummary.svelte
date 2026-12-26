<script lang="ts">
  import { CLI_NAMES, type CallRecord, type Role, type Run } from './api';
  import { agentTaskText } from './agents';
  import { choiceText } from './effort';
  import { cost, duration, integer } from './format';
  import { rolesText } from './skills';
  import { taskCounts } from './usage';
  import FileList from './FileList.svelte';
  import ReproductionEvidence from './ReproductionEvidence.svelte';

  type Props = {
    run: Run;
    commandsText: string;
    copyError?: string | null;
  };

  let {
    run,
    commandsText,
    copyError = null,
  }: Props = $props();

  const ROLE_LABELS: Record<Role, string> = {
    drafter: 'Redactar',
    reviewer: 'Revisar',
    implementer: 'Implementar',
  };

  const calls = $derived(run.calls ?? []);
  const files = $derived(run.result?.files ?? []);
  const reproduction = $derived(run.reproduction ?? null);
  const counts = $derived(taskCounts(run));
  const agents = $derived(run.agents ?? []);
  const projectNote = $derived(
    run.kind === 'project'
      ? `Hasta que fusiones la pull request, tu rama ${run.project.baseBranch} sigue casi vacía. Después de fusionarla, actualízala con git pull antes de pedir más cambios; o pide el siguiente partiendo de esta rama.`
      : null,
  );

  function formatNumber(value: number | null | undefined): string {
    return typeof value === 'number' ? integer(value) : 'desconocido';
  }

  function cliName(call: CallRecord): string {
    return CLI_NAMES[call.choice.cli] ?? call.choice.cli;
  }

  function modelText(call: CallRecord): string {
    const base = choiceText(call.choice);
    const answered = call.usage?.model;
    if (typeof answered === 'string' && answered.trim() !== '') {
      return `${base} (${answered})`;
    }
    return base;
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
    La rama activa y los archivos del repositorio no han cambiado.
    {#if run.pushed}
      La rama está también en {run.pushed.remote}.
    {:else}
      Nada se sube ni se fusiona sin que lo pidas.
    {/if}
  </p>
  {#if projectNote}
    <p class="branch-note project-note">{projectNote}</p>
  {/if}

  {#if agents.length > 0}
    <section class="delivery-section" aria-labelledby="delivered-agents-title">
      <h3 id="delivered-agents-title">Agentes</h3>
      <ul class="delivered-skills">
        {#each agents as agent (agent.id)}
          <li>
            <span class="delivered-skill-name">{agent.name}</span>
            <span class="delivered-skill-roles">{agentTaskText(agent)}</span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if (run.skills?.length ?? 0) > 0}
    <section class="delivery-section" aria-labelledby="delivered-skills-title">
      <h3 id="delivered-skills-title">Skills</h3>
      <ul class="delivered-skills">
        {#each run.skills ?? [] as skill (skill.id)}
          <li>
            <span class="delivered-skill-name">{skill.name}</span>
            {#if skill.roles.length === 0}
              <span class="delivered-skill-roles">solo para agentes</span>
            {:else}
              <span class="delivered-skill-roles">
                para {rolesText(skill.roles)}
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section class="delivery-section" aria-labelledby="delivery-commands-title">
    <h3 id="delivery-commands-title">Órdenes para verla y compararla</h3>
    <pre class="commands">{commandsText}</pre>
    {#if copyError}
      <p class="copy-error" role="alert">{copyError}</p>
    {/if}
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
      <FileList {files} />
    {/if}
  </section>

  <section class="delivery-section" aria-labelledby="delivery-usage-title">
    <h3 id="delivery-usage-title">Uso</h3>
    {#if counts}
      <p class="task-counts">
        {integer(counts.firstTry)} de {integer(counts.tasks)}
        {counts.tasks === 1 ? 'tarea' : 'tareas'} a la primera{counts.escalated >
        0
          ? `, ${integer(counts.escalated)} con el modelo de refuerzo`
          : ''}
      </p>
    {/if}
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
                <th scope="row">
                  {ROLE_LABELS[call.role] ?? call.role}{call.agent
                    ? ` · ${call.agent}`
                    : ''}
                </th>
                <td>{cliName(call)}</td>
                <td><code>{modelText(call)}</code></td>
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

  .delivered-skills {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }

  .delivered-skills li {
    display: flex;
    flex-wrap: wrap;
    gap: 0 6px;
    min-width: 0;
  }

  .delivered-skill-name {
    font-weight: 600;
  }

  .delivered-skill-roles {
    color: var(--tenue);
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

  .copy-error {
    color: var(--ojo);
    overflow-wrap: anywhere;
  }

  .task-counts {
    margin: 0 0 8px;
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
