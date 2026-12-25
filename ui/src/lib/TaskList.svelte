<script lang="ts">
  import type { Phase, RunAgent, Task } from './api';
  import { agentName } from './agents';
  import Markdown from './Markdown.svelte';

  type Props = {
    tasks: Task[];
    phase?: Phase | null;
    resumePhase?: Phase | null;
    /** Si no trabaja nadie, la tarea empezada queda «Sin terminar». */
    working?: boolean;
    /** Solo título y estado. */
    compact?: boolean;
    agents?: RunAgent[];
  };

  let {
    tasks,
    phase = null,
    resumePhase = null,
    working = true,
    compact = false,
    agents = [],
  }: Props = $props();

  const activeIndex = $derived.by(() => {
    const effective =
      phase?.name === 'needsHelp' ? resumePhase : phase;
    if (effective?.name === 'implementing') return effective.task;
    return null;
  });

  function statusFor(task: Task, index: number): string {
    if (task.commit !== null && task.commit !== undefined) return 'Hecha';
    if (activeIndex !== null && index < activeIndex) return 'Hecha';
    if (index === activeIndex) return working ? 'En curso' : 'Sin terminar';
    return 'Pendiente';
  }
</script>

{#if tasks.length === 0}
  <p class="muted">Sin tareas.</p>
{:else}
  <ol class="task-list">
    {#each tasks as task, index (index)}
      {@const status = statusFor(task, index)}
      <li class="task" data-status={status}>
        <div class="task-head">
          <p class="task-title">{task.title}</p>
          <span class="task-status status-{status.toLowerCase().replace(' ', '-')}">
            {status}
          </span>
        </div>
        {#if !compact && task.agent}
          <p class="task-agent">
            {task.commit !== null && task.commit !== undefined
              ? `Hecha por ${agentName(agents, task.agent)}`
              : `La hace ${agentName(agents, task.agent)}`}
          </p>
        {/if}
        {#if !compact && (task.files ?? []).length > 0}
          <p class="task-files">
            <span class="label">Archivos:</span>
            {#each task.files as file, fileIndex (fileIndex)}
              {#if fileIndex > 0}{', '}{/if}<code>{file}</code>
            {/each}
          </p>
        {/if}
        {#if !compact && (task.instructions ?? '').trim() !== ''}
          <div class="task-instructions">
            <Markdown source={task.instructions} headingOffset={3} />
          </div>
        {/if}
      </li>
    {/each}
  </ol>
{/if}

<style>
  .task-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .task {
    min-width: 0;
    padding: 12px 0;
    border-top: 1px solid var(--linea);
  }

  .task:first-child {
    padding-top: 0;
    border-top: 0;
  }

  .task-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
  }

  .task-title {
    flex: 1 1 12rem;
    min-width: 0;
    margin: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .task-status {
    flex: none;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .task-status.status-hecha {
    color: var(--bien);
  }

  .task-status.status-en-curso {
    color: var(--maq);
  }

  .task-agent {
    margin: 4px 0 0;
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .task-agent::first-letter {
    text-transform: uppercase;
  }

  .task-files {
    margin: 4px 0 0;
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .task-files code,
  .task-instructions :global(code) {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .label {
    font-weight: 600;
  }

  .task-instructions {
    margin-top: 6px;
    min-width: 0;
  }
</style>
