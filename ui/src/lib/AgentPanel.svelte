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
    <p class="status" role="status">Comprobando agentes…</p>
  {/if}

  {#if failed}
    <p class="error" role="alert">
      No se pudieron comprobar los agentes. Inténtalo de nuevo.
    </p>
  {/if}

  {#if reports.length > 0}
    <ul class="agents">
      {#each reports as report (report.id)}
        <li class="agent" class:missing={!report.installed}>
          <h3>{report.name}</h3>
          {#if report.installed}
            {#if report.path}
              <p class="path">{report.path}</p>
            {/if}
            <p>
              {report.version
                ? `Versión ${report.version}`
                : 'Versión desconocida'}
            </p>
            <p>{sessionText[report.session]}</p>
            {#if report.problem}
              <p class="problem">{problemText[report.problem]}</p>
            {/if}
          {:else}
            <p>No encontrado</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  :global(:root) {
    color-scheme: light dark;
    --bg: #f4f4f2;
    --surface: #ffffff;
    --text: #1b1b1b;
    --muted: #555555;
    --border: #767676;
    --accent: #0b57d0;
    --accent-text: #ffffff;
    --problem: #8a3b00;
    --error: #a3231b;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --bg: #121212;
      --surface: #1e1e1e;
      --text: #f0f0f0;
      --muted: #bdbdbd;
      --border: #8c8c8c;
      --accent: #8ab4f8;
      --accent-text: #0b2a52;
      --problem: #ffb59a;
      --error: #ffb4ab;
    }
  }

  .agent-panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  .panel-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem 1rem;
  }

  h2 {
    margin: 0;
    font-size: 1.25rem;
  }

  button {
    padding: 0.5rem 0.9rem;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-text);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  button:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  button:disabled {
    border-color: var(--border);
    background: transparent;
    color: var(--muted);
    cursor: not-allowed;
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .status,
  .error {
    margin: 0;
    padding: 0.75rem 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .status {
    color: var(--text);
  }

  .error {
    border-color: var(--error);
    color: var(--error);
  }

  .agents {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .agent {
    min-width: 0;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    color: var(--text);
  }

  .agent h3 {
    margin: 0 0 0.5rem;
    font-size: 1.05rem;
  }

  .agent p {
    margin: 0.2rem 0;
    overflow-wrap: anywhere;
  }

  .agent.missing p {
    color: var(--muted);
  }

  .agent .path {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
  }

  .agent .problem {
    color: var(--problem);
    font-weight: 600;
  }

  @media (min-width: 640px) {
    .agents {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    }
  }
</style>
