<script lang="ts">
  import type { Project, RunSummary } from './api';
  import { runGroup, runLine } from './phases';
  import RunDot from './RunDot.svelte';

  type Props = {
    projects: Project[];
    runs?: RunSummary[];
    activeProjectId: string | null;
    activeRunId?: string | null;
    agentsActive?: boolean;
    adding?: boolean;
    narrow?: boolean;
    open?: boolean;
    onSelectProject: (id: string) => void;
    onSelectRun?: (projectId: string, runId: string) => void;
    onAddProject: () => void;
    onCreateProject?: () => void;
    onAgents: () => void;
  };

  let {
    projects,
    runs = [],
    activeProjectId,
    activeRunId = null,
    agentsActive = false,
    adding = false,
    narrow = false,
    open = false,
    onSelectProject,
    onSelectRun,
    onAddProject,
    onCreateProject,
    onAgents,
  }: Props = $props();

  const runsByProject = $derived.by(() => {
    const result = new Map<string, RunSummary[]>();
    const finished = new Map<string, number>();
    for (const run of runs) {
      if (runGroup(run) === 'Terminadas') {
        const count = finished.get(run.projectId) ?? 0;
        if (count >= 3) continue;
        finished.set(run.projectId, count + 1);
      }
      const list = result.get(run.projectId) ?? [];
      list.push(run);
      result.set(run.projectId, list);
    }
    return result;
  });

  function titleFor(run: RunSummary): string {
    return run.title || run.request;
  }

  function kindLabel(run: RunSummary): string {
    if (run.kind === 'project') return 'Proyecto nuevo';
    return run.kind === 'bug' ? 'Bug' : 'Cambio';
  }
</script>

<aside
  class="sidebar"
  class:open={narrow && open}
  hidden={narrow && !open}
  id="main-sidebar"
>
  <nav aria-label="Navegación principal">
    <h2 class="visually-hidden">Proyectos</h2>
    {#if projects.length === 0}
      <p class="empty muted">Todavía no hay proyectos.</p>
    {:else}
      <div class="projects">
        {#each projects as project (project.id)}
          <div class="project-group">
            <button
              type="button"
              class="project-button"
              class:active={activeProjectId === project.id}
              aria-current={activeProjectId === project.id ? 'page' : undefined}
              onclick={() => onSelectProject(project.id)}
            >
              {project.name}
            </button>
            {#if (runsByProject.get(project.id) ?? []).length > 0}
              <ul class="run-list">
                {#each runsByProject.get(project.id) ?? [] as run (run.id)}
                  <li>
                    <button
                      type="button"
                      class="run-button"
                      class:active={activeRunId === run.id}
                      aria-current={activeRunId === run.id ? 'page' : undefined}
                      onclick={() => onSelectRun?.(run.projectId, run.id)}
                    >
                      <RunDot
                        phase={run.phase}
                        working={run.working}
                        taskCount={run.taskCount}
                        stopped={run.stopped}
                      />
                      <span class="run-title" title={titleFor(run)}>{titleFor(run)}</span>
                      <span class="visually-hidden">
                        {kindLabel(run)}, {runLine(run)}
                      </span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
    <div class="sidebar-actions">
      <button
        type="button"
        class="sidebar-action"
        onclick={onAddProject}
        disabled={adding}
      >
        Añadir proyecto
      </button>
      <button
        type="button"
        class="sidebar-action"
        onclick={() => onCreateProject?.()}
        disabled={adding}
      >
        Crear proyecto
      </button>
      <button
        type="button"
        class="sidebar-action"
        class:active={agentsActive}
        aria-current={agentsActive ? 'page' : undefined}
        onclick={onAgents}
      >
        Agentes y cuentas
      </button>
    </div>
  </nav>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
  }

  .sidebar[hidden] {
    display: none;
  }

  nav {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  /* Solo se desplaza la lista: las acciones quedan siempre a la vista. */
  .projects {
    position: relative;
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 96px;
    margin-bottom: 18px;
    overflow-y: auto;
  }

  .empty {
    margin: 0;
    padding: 5px 8px;
    font-size: 13px;
  }

  .project-group {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .project-button,
  .run-button,
  .sidebar-action {
    justify-content: flex-start;
    width: 100%;
    min-width: 0;
    border: 1px solid transparent;
    background: transparent;
    text-align: left;
  }

  .project-button {
    display: flex;
    padding: 5px 8px;
    border-radius: 7px;
    font-size: 13px;
    font-weight: 600;
    color: var(--tinta);
    overflow-wrap: anywhere;
  }

  .project-button:hover:not(:disabled) {
    background: var(--hoja);
  }

  .project-button.active,
  .project-button[aria-current='page'] {
    border-color: var(--linea);
    background: var(--hoja);
    color: var(--tinta);
  }

  .run-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0 0 0 8px;
    list-style: none;
    min-width: 0;
  }

  .run-button {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 8px;
    border-radius: 7px;
    color: var(--tenue);
    font-size: 13px;
    font-weight: 400;
    line-height: 1.3;
  }

  .run-button:hover:not(:disabled) {
    background: var(--hoja);
    color: var(--tinta);
  }

  .run-button.active,
  .run-button[aria-current='page'] {
    border-color: var(--linea);
    background: var(--hoja);
    color: var(--tinta);
  }

  .run-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sidebar-actions {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 2px;
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--linea);
  }

  .sidebar-action {
    min-height: 32px;
    border-radius: 7px;
    color: var(--tenue);
    font-size: 13px;
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  .sidebar-action:hover:not(:disabled) {
    background: var(--hoja);
    color: var(--tinta);
  }

  .sidebar-action.active,
  .sidebar-action[aria-current='page'] {
    border-color: var(--linea);
    background: var(--hoja);
    color: var(--tinta);
  }

  .sidebar-action:disabled {
    border-color: transparent;
    background: transparent;
  }
</style>
