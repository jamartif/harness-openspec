<script lang="ts">
  import type { Run, RunEvent } from './api';
  import { isWorkPhase, runLine } from './phases';
  import TaskList from './TaskList.svelte';

  type Props = {
    run: Run;
    working?: boolean;
    lastEvent?: RunEvent | null;
  };

  let { run, working = true, lastEvent = null }: Props = $props();

  const EVENT_KIND_LABELS: Record<RunEvent['kind'], string> = {
    info: 'Información',
    warning: 'Aviso',
    error: 'Error',
  };

  const tasks = $derived(run.change?.tasks ?? []);

  const workPhrase = $derived.by(() => {
    if (!isWorkPhase(run.phase)) return '';
    return runLine({
      phase: run.phase,
      working: true,
      taskCount: tasks.length,
      stopped: false,
    });
  });

  const nextPhrase = $derived.by(() => {
    if (!isWorkPhase(run.phase)) return '';
    switch (run.phase.name) {
      case 'scoping':
        return 'Después podrás decidir el alcance.';
      case 'preparing':
        if (run.depth === 'full') return 'Después podrás decidir el alcance.';
        return 'Después podrás leer la propuesta y decidir.';
      case 'drafting':
      case 'reviewingSpec':
        return 'Después podrás leer la propuesta y decidir.';
      case 'implementing':
      case 'reviewingDiff':
        return 'Después podrás leer el resultado y decidir.';
      case 'delivering':
        return 'Después podrás ver la rama entregada.';
    }
  });
</script>

<section class="work-summary" aria-label="Resumen">
  <div>
    <h2>Lo que pediste</h2>
    <p class="request">{run.request}</p>
  </div>

  {#if tasks.length > 0}
    <TaskList
      compact
      tasks={tasks}
      phase={run.phase}
      resumePhase={run.help?.resumePhase ?? null}
      {working}
    />
  {:else if workPhrase}
    <p class="work-phrase">{workPhrase}. {nextPhrase}</p>
  {/if}

  {#if lastEvent}
    <p class="last-event">
      <span class="event-kind">{EVENT_KIND_LABELS[lastEvent.kind] ?? lastEvent.kind}</span>
      <span class="event-message">{lastEvent.message}</span>
    </p>
  {/if}
</section>

<style>
  .work-summary {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
  }

  .request {
    margin: 0;
    color: var(--tinta);
    font: 15.5px/1.6 ui-serif, 'New York', Georgia, serif;
    max-width: 62ch;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .work-phrase {
    margin: 0;
    max-width: 62ch;
    overflow-wrap: anywhere;
  }

  .last-event {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding-top: 10px;
    border-top: 1px solid var(--linea);
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .event-kind {
    color: var(--tinta);
    font-weight: 600;
  }

  .event-message {
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
