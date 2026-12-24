<script lang="ts">
  import { onMount } from 'svelte';
  import { getRun, toAppError, type Run } from './api';
  import { runStatusText } from './phases';

  type Props = {
    runId: string;
    onBack?: () => void;
  };

  let { runId, onBack }: Props = $props();

  let run = $state<Run | null>(null);
  let working = $state(false);
  let lastError = $state<string | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let destroyed = false;

  async function load() {
    loading = true;
    loadError = null;
    try {
      const details = await getRun(runId);
      if (destroyed) return;
      run = details.run;
      working = details.working;
      lastError = details.lastError;
    } catch (error) {
      if (destroyed) return;
      loadError = toAppError(error).message;
    } finally {
      if (!destroyed) loading = false;
    }
  }

  onMount(() => {
    destroyed = false;
    void load();
    return () => {
      destroyed = true;
    };
  });
</script>

<section class="run-view" aria-labelledby="run-view-title">
  {#if onBack}
    <button type="button" onclick={onBack}>Volver al proyecto</button>
  {/if}
  <h1 id="run-view-title">Ejecución</h1>

  {#if loading}
    <p class="notice" role="status">Cargando ejecución…</p>
  {:else if loadError}
    <p class="notice error" role="alert">{loadError}</p>
  {:else if run}
    <section class="run-card" aria-label="Petición y estado">
      <h2>Petición</h2>
      <p class="request">{run.request}</p>
      <p class="state">
        <span class="muted">Estado:</span>
        <strong>{runStatusText(run.phase, working)}</strong>
      </p>
      {#if lastError}
        <p class="notice error" role="alert">{lastError}</p>
      {/if}
    </section>
  {/if}
</section>

<style>
  .run-view {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.75rem;
    min-width: 0;
  }

  .run-card {
    width: 100%;
    min-width: 0;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .request {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .state {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0;
  }
</style>
