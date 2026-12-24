<script lang="ts">
  import { onMount } from 'svelte';
  import AgentPanel from './lib/AgentPanel.svelte';
  import ProjectView from './lib/ProjectView.svelte';
  import RunView from './lib/RunView.svelte';
  import Sidebar from './lib/Sidebar.svelte';
  import {
    addProject,
    listProjects,
    pickFolder,
    toAppError,
    type Project,
  } from './lib/api';

  type View =
    | { kind: 'home' }
    | {
        kind: 'project';
        projectId: string;
        settingsOpen: boolean;
        detectOnOpen: boolean;
      }
    | { kind: 'run'; projectId: string; runId: string }
    | { kind: 'agents' };

  let projects = $state<Project[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let addError = $state<string | null>(null);
  let adding = $state(false);
  let view = $state<View>({ kind: 'home' });
  let destroyed = false;

  const selectedProject = $derived.by(() => {
    if (view.kind !== 'project') return null;
    const id = view.projectId;
    return projects.find((project) => project.id === id) ?? null;
  });

  function sortProjects(list: Project[]): Project[] {
    return [...list].sort((a, b) => a.name.localeCompare(b.name, 'es'));
  }

  async function loadProjects() {
    loading = true;
    loadError = null;
    try {
      const list = await listProjects();
      if (destroyed) return;
      projects = sortProjects(list);
    } catch (error) {
      if (destroyed) return;
      loadError = toAppError(error).message;
    } finally {
      if (!destroyed) loading = false;
    }
  }

  onMount(() => {
    destroyed = false;
    void loadProjects();
    return () => {
      destroyed = true;
    };
  });

  async function handleAddProject() {
    if (adding) return;
    adding = true;
    addError = null;
    try {
      const path = await pickFolder();
      if (path === null) return;
      const result = await addProject(path);
      if (destroyed) return;
      const { project, existing } = result;
      if (existing) {
        const hasProject = projects.some((item) => item.id === project.id);
        projects = sortProjects(
          hasProject
            ? projects.map((item) =>
                item.id === project.id ? project : item,
              )
            : [...projects, project],
        );
        view = {
          kind: 'project',
          projectId: project.id,
          settingsOpen: false,
          detectOnOpen: false,
        };
      } else {
        projects = sortProjects([
          ...projects.filter((item) => item.id !== project.id),
          project,
        ]);
        view = {
          kind: 'project',
          projectId: project.id,
          settingsOpen: true,
          detectOnOpen: true,
        };
      }
    } catch (error) {
      if (destroyed) return;
      addError = toAppError(error).message;
    } finally {
      if (!destroyed) adding = false;
    }
  }

  function handleSelectProject(id: string) {
    addError = null;
    view = {
      kind: 'project',
      projectId: id,
      settingsOpen: false,
      detectOnOpen: false,
    };
  }

  function handleOpenRun(projectId: string, runId: string) {
    addError = null;
    view = { kind: 'run', projectId, runId };
  }

  function handleProjectUpdated(updated: Project) {
    projects = sortProjects(
      projects.map((project) =>
        project.id === updated.id ? updated : project,
      ),
    );
  }

  function handleProjectRemoved(id: string) {
    projects = projects.filter((project) => project.id !== id);
    if (
      (view.kind === 'project' || view.kind === 'run') &&
      view.projectId === id
    ) {
      view = { kind: 'home' };
    }
  }

  function handleBackFromRun() {
    if (view.kind === 'run') {
      view = {
        kind: 'project',
        projectId: view.projectId,
        settingsOpen: false,
        detectOnOpen: false,
      };
    }
  }

  function handleOpenProjectSettings() {
    if (view.kind === 'run') {
      view = {
        kind: 'project',
        projectId: view.projectId,
        settingsOpen: true,
        detectOnOpen: false,
      };
    }
  }

  function handleDetectOnOpenConsumed(projectId: string) {
    if (
      view.kind === 'project' &&
      view.projectId === projectId &&
      view.detectOnOpen
    ) {
      view = { ...view, detectOnOpen: false };
    }
  }
</script>

<div class="app-shell">
  <div class="titlebar" data-tauri-drag-region aria-hidden="true"></div>
  <Sidebar
    {projects}
    activeProjectId={view.kind === 'project' || view.kind === 'run'
      ? view.projectId
      : null}
    agentsActive={view.kind === 'agents'}
    {adding}
    onSelectProject={handleSelectProject}
    onAddProject={() => void handleAddProject()}
    onAgents={() => {
      addError = null;
      view = { kind: 'agents' };
    }}
  />

  <main class="content screen-legacy">
    {#if addError}
      <p class="notice error" role="alert">{addError}</p>
    {/if}

    {#if loading}
      <p class="notice" role="status">Cargando proyectos…</p>
    {:else if loadError}
      <div class="notice error" role="alert">
        <p>{loadError}</p>
        <button type="button" onclick={() => void loadProjects()}>
          Reintentar
        </button>
      </div>
    {:else if view.kind === 'agents'}
      <section aria-labelledby="agents-title">
        <h1 id="agents-title">Agentes</h1>
        <AgentPanel />
      </section>
    {:else if view.kind === 'project' && selectedProject}
      <ProjectView
        project={selectedProject}
        openSettingsInitially={view.settingsOpen}
        detectOnOpen={view.detectOnOpen}
        onDetectOnOpenConsumed={() =>
          handleDetectOnOpenConsumed(selectedProject.id)}
        onOpenRun={(runId) =>
          handleOpenRun(selectedProject.id, runId)}
        onProjectUpdated={handleProjectUpdated}
        onProjectRemoved={handleProjectRemoved}
      />
    {:else if view.kind === 'run'}
      <RunView
        runId={view.runId}
        onBack={handleBackFromRun}
        onOpenProjectSettings={handleOpenProjectSettings}
      />
    {:else if projects.length === 0}
      <section class="empty-state" aria-labelledby="welcome-title">
        <h1 id="welcome-title">Cambia tus proyectos sin usar la terminal</h1>
        <p>
          Harness OpenSpec añade un repositorio git de tu ordenador y te deja
          pedir un cambio con tus palabras. Los agentes redactan la propuesta e
          implementan las tareas en una copia aparte, y la app ejecuta tus
          comprobaciones.
        </p>
        <p>
          Antes de entregar nada, revisas el resultado y decides si se crea la
          rama.
        </p>
        <button
          type="button"
          class="primary"
          onclick={() => void handleAddProject()}
          disabled={adding}
        >
          Añadir proyecto
        </button>
      </section>
    {:else}
      <section class="empty-state" aria-labelledby="select-title">
        <h1 id="select-title">Selecciona un proyecto</h1>
        <p>
          Elige un proyecto en la barra lateral o añade otro para empezar.
        </p>
      </section>
    {/if}
  </main>
</div>

<style>
  .empty-state {
    max-width: 40rem;
    padding: 1.5rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .empty-state p {
    max-width: 36rem;
  }
</style>
