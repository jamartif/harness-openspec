<script lang="ts">
  import { onMount } from 'svelte';
  import {
    detectAgents,
    type AgentProblem,
    type AgentReport,
    type AgentSession,
  } from './api';

  let reports = $state<AgentReport[]>([]);
  let checking = $state(true);
  let failed = $state(false);

  const sessionText: Record<AgentSession, string> = {
    signedIn: 'Sesión iniciada',
    signedOut: 'Sesión no iniciada',
    unknown: 'Sesión desconocida',
  };

  const problemText: Record<AgentProblem, string> = {
    timeout: 'La consulta tardó demasiado',
    failed: 'La consulta falló',
    unrecognizedOutput: 'Respuesta no reconocida',
  };

  async function check() {
    failed = false;
    checking = true;
    try {
      reports = await detectAgents();
    } catch {
      failed = true;
    } finally {
      checking = false;
    }
  }

  function retry() {
    if (checking) return;
    void check();
  }

  onMount(() => {
    void check();
  });
</script>

<section class="agent-panel" aria-labelledby="agent-panel-title">
  <div class="panel-header">
    <h2 id="agent-panel-title">Agentes</h2>
    <button type="button" onclick={retry} disabled={checking}>
      Volver a comprobar
    </button>
  </div>

  {#if checking}
    <p class="notice status" role="status">Comprobando agentes…</p>
  {/if}

  {#if failed}
    <p class="notice error" role="alert">
      No se pudieron comprobar los agentes. Inténtalo de nuevo.
    </p>
  {/if}

  {#if reports.length > 0}
    <ul class="agents">
      {#each reports as report (report.id)}
        <li class="agent" class:missing={!report.installed}>
          <h3>{report.name}</h3>
          {#if report.installed}
            <p class="version">
              {report.version
                ? `Versión ${report.version}`
                : 'Versión desconocida'}
            </p>
            <p class="session">{sessionText[report.session]}</p>
            {#if report.path}
              <p class="path">{report.path}</p>
            {/if}
            {#if report.problem}
              <p class="problem">{problemText[report.problem]}</p>
            {/if}
          {:else}
            <p class="missing-text">No encontrado</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .agent-panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .panel-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 16px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 21px;
    font-weight: 650;
    letter-spacing: -0.018em;
    line-height: 1.25;
  }

  .agents {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .agent {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 13px 2px;
    border-top: 1px solid var(--linea);
  }

  .agent h3 {
    margin: 0 0 3px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
  }

  .agent p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .agent .path {
    color: var(--tenue);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 12.5px;
  }

  .agent.missing p {
    color: var(--tenue);
  }

  .agent .problem {
    color: var(--ojo);
    font-weight: 600;
  }
</style>
