<script lang="ts">
  import type { Project } from './api';

  type Props = {
    projects: Project[];
    activeProjectId: string | null;
    agentsActive?: boolean;
    adding?: boolean;
    onSelectProject: (id: string) => void;
    onAddProject: () => void;
    onAgents: () => void;
  };

  let {
    projects,
    activeProjectId,
    agentsActive = false,
    adding = false,
    onSelectProject,
    onAddProject,
    onAgents,
  }: Props = $props();
</script>

<aside class="sidebar">
  <p class="app-name">Harness OpenSpec</p>
  <nav aria-label="Navegación principal">
    <h2>Proyectos</h2>
    {#if projects.length === 0}
      <p class="muted">Todavía no hay proyectos.</p>
    {:else}
      <ul class="nav-list">
        {#each projects as project (project.id)}
          <li>
            <button
              type="button"
              class="nav-button"
              class:active={activeProjectId === project.id}
              aria-current={activeProjectId === project.id ? 'page' : undefined}
              onclick={() => onSelectProject(project.id)}
            >
              {project.name}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="sidebar-actions">
      <button
        type="button"
        class="primary"
        onclick={onAddProject}
        disabled={adding}
      >
        Añadir proyecto
      </button>
      <button
        type="button"
        class="nav-button"
        class:active={agentsActive}
        aria-current={agentsActive ? 'page' : undefined}
        onclick={onAgents}
      >
        Agentes
      </button>
    </div>
  </nav>
</aside>

<style>
  .app-name {
    margin: 0 0 1rem;
    font-weight: 700;
    font-size: 1.05rem;
  }

  h2 {
    margin: 0 0 0.5rem;
    font-size: 0.9rem;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .sidebar-actions {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.5rem;
    margin-top: 0.75rem;
  }
</style>
