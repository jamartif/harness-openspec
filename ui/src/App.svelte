<script lang="ts">
  import { onMount, tick } from 'svelte';
  import icon from './assets/icon.png';
  import AgentPanel from './lib/AgentPanel.svelte';
  import NewProject from './lib/NewProject.svelte';
  import ProjectAgents from './lib/ProjectAgents.svelte';
  import ProjectDrift from './lib/ProjectDrift.svelte';
  import ProjectSettings from './lib/ProjectSettings.svelte';
  import ProjectSkills from './lib/ProjectSkills.svelte';
  import ProjectUsage from './lib/ProjectUsage.svelte';
  import ProjectView from './lib/ProjectView.svelte';
  import RunView from './lib/RunView.svelte';
  import Sidebar from './lib/Sidebar.svelte';
  import {
    addProject,
    listProjects,
    listRuns,
    pickFolder,
    toAppError,
    type ActiveSkill,
    type Project,
    type ProjectAgent,
    type RunSummary,
  } from './lib/api';

  type View =
    | { kind: 'home' }
    | { kind: 'new-project' }
    | { kind: 'project'; projectId: string }
    | { kind: 'settings'; projectId: string; detectOnOpen: boolean }
    | { kind: 'run'; projectId: string; runId: string }
    | { kind: 'usage'; projectId: string }
    | { kind: 'drift'; projectId: string }
    | { kind: 'skills'; projectId: string }
    | { kind: 'project-agents'; projectId: string }
    | { kind: 'agents' };

  function readNarrow(): boolean {
    if (typeof window === 'undefined') return false;
    if (typeof window.matchMedia === 'function') {
      return window.matchMedia('(max-width: 759px)').matches;
    }
    return window.innerWidth < 760;
  }

  let projects = $state<Project[]>([]);
  let runs = $state<RunSummary[]>([]);
  let warnings = $state<string[]>([]);
  let runsLoading = $state(true);
  let runsError = $state<string | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let addError = $state<string | null>(null);
  let adding = $state(false);
  let view = $state<View>({ kind: 'home' });
  let narrow = $state(readNarrow());
  let menuOpen = $state(false);
  let menuButton = $state<HTMLButtonElement>();
  let destroyed = false;

  let runsSeq = 0;
  let runsApplied = 0;
  let runsInFlight = 0;
  let queuedRefresh = false;
  let mediaQuery: MediaQueryList | null = null;

  const currentProject = $derived.by(() => {
    if (
      view.kind === 'project' ||
      view.kind === 'settings' ||
      view.kind === 'usage' ||
      view.kind === 'drift' ||
      view.kind === 'skills' ||
      view.kind === 'project-agents' ||
      view.kind === 'run'
    ) {
      const id = view.projectId;
      return projects.find((project) => project.id === id) ?? null;
    }
    return null;
  });

  const restInert = $derived(narrow && menuOpen);

  function inertAttribute(node: HTMLElement, active: boolean) {
    if (active) node.setAttribute('inert', '');
    else node.removeAttribute('inert');
    return {
      update(next: boolean) {
        if (next) node.setAttribute('inert', '');
        else node.removeAttribute('inert');
      },
    };
  }

  function sortProjects(list: Project[]): Project[] {
    return [...list].sort((a, b) => a.name.localeCompare(b.name, 'es'));
  }

  function defaultView(
    projectList: Project[] = projects,
    runList: RunSummary[] = runs,
  ): View {
    if (projectList.length === 0) return { kind: 'home' };
    const latest = runList.find((run) =>
      projectList.some((project) => project.id === run.projectId),
    );
    return {
      kind: 'project',
      projectId: latest?.projectId ?? projectList[0].id,
    };
  }

  async function fetchRuns() {
    if (destroyed) return;
    const seq = ++runsSeq;
    runsInFlight += 1;
    try {
      const result = await listRuns();
      if (destroyed) return;
      if (seq < runsApplied) return;
      runsApplied = seq;
      runs = result.items;
      warnings = result.warnings;
      runsError = null;
      runsLoading = false;
    } catch (error) {
      if (destroyed) return;
      if (seq < runsApplied) return;
      runsApplied = seq;
      runsLoading = false;
      runsError = toAppError(error).message;
    } finally {
      runsInFlight -= 1;
      if (!destroyed && runsInFlight === 0 && queuedRefresh) {
        queuedRefresh = false;
        void fetchRuns();
      }
    }
  }

  function refreshRunsNow() {
    if (destroyed) return;
    void fetchRuns();
  }

  /** Un aviso durante una consulta la repite al terminar. */
  function queueRunsRefresh() {
    if (destroyed) return;
    if (runsInFlight > 0) {
      queuedRefresh = true;
      return;
    }
    void fetchRuns();
  }

  function handleRunChanged() {
    queueRunsRefresh();
  }

  async function init() {
    loading = true;
    loadError = null;
    const runsPromise = fetchRuns();
    let list: Project[];
    try {
      list = await listProjects();
    } catch (error) {
      if (destroyed) return;
      loadError = toAppError(error).message;
      loading = false;
      return;
    }
    if (destroyed) return;
    projects = sortProjects(list);
    await runsPromise;
    if (destroyed) return;
    loading = false;
    if (projects.length === 0) {
      view = { kind: 'home' };
    } else if (view.kind === 'home') {
      view = defaultView(projects, runs);
    }
  }

  function handleWindowFocus() {
    refreshRunsNow();
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !menuOpen) return;
    event.preventDefault();
    menuOpen = false;
    void tick().then(() => {
      menuButton?.focus();
    });
  }

  function updateNarrow() {
    const next = mediaQuery
      ? mediaQuery.matches
      : typeof window !== 'undefined'
        ? window.innerWidth < 760
        : false;
    if (next === narrow) return;
    narrow = next;
    if (!next) menuOpen = false;
  }

  onMount(() => {
    destroyed = false;
    void init();

    window.addEventListener('focus', handleWindowFocus);
    window.addEventListener('keydown', handleKeydown);
    window.addEventListener('resize', updateNarrow);
    if (typeof window.matchMedia === 'function') {
      mediaQuery = window.matchMedia('(max-width: 759px)');
      mediaQuery.addEventListener?.('change', updateNarrow);
    }

    return () => {
      destroyed = true;
      runsSeq += 1;
      window.removeEventListener('focus', handleWindowFocus);
      window.removeEventListener('keydown', handleKeydown);
      window.removeEventListener('resize', updateNarrow);
      mediaQuery?.removeEventListener?.('change', updateNarrow);
    };
  });

  $effect(() => {
    if (!runs.some((run) => run.working)) return;
    const timer = setInterval(() => {
      if (destroyed || runsInFlight > 0) return;
      void fetchRuns();
    }, 2000);
    return () => clearInterval(timer);
  });

  async function focusScreenTitle() {
    await tick();
    const heading = document.querySelector<HTMLElement>('.screen-host h1');
    if (!heading) return;
    if (!heading.hasAttribute('tabindex')) {
      heading.setAttribute('tabindex', '-1');
    }
    heading.focus();
  }

  function closeMenuToTitle() {
    if (!narrow || !menuOpen) return;
    menuOpen = false;
    void focusScreenTitle();
  }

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
        view = { kind: 'project', projectId: project.id };
        refreshRunsNow();
        closeMenuToTitle();
      } else {
        projects = sortProjects([
          ...projects.filter((item) => item.id !== project.id),
          project,
        ]);
        view = {
          kind: 'settings',
          projectId: project.id,
          detectOnOpen: true,
        };
        refreshRunsNow();
        closeMenuToTitle();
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
    view = { kind: 'project', projectId: id };
    closeMenuToTitle();
  }

  function handleCreateProject() {
    addError = null;
    view = { kind: 'new-project' };
    closeMenuToTitle();
  }

  async function focusRequestText() {
    await tick();
    if (destroyed) return;
    document.querySelector<HTMLTextAreaElement>('#request-text')?.focus();
  }

  function handleProjectCreated(project: Project) {
    if (destroyed) return;
    addError = null;
    projects = sortProjects([
      ...projects.filter((item) => item.id !== project.id),
      project,
    ]);
    view = { kind: 'project', projectId: project.id };
    void focusRequestText();
  }

  function handleCancelNewProject() {
    addError = null;
    view = defaultView();
  }

  function handleSelectAgents() {
    addError = null;
    view = { kind: 'agents' };
    closeMenuToTitle();
  }

  function handleOpenRun(projectId: string, runId: string, changed = false) {
    addError = null;
    view = { kind: 'run', projectId, runId };
    if (changed) refreshRunsNow();
    closeMenuToTitle();
  }

  function handleRunStarted(runId: string) {
    if (view.kind !== 'run') return;
    handleOpenRun(view.projectId, runId, true);
  }

  function handleProjectUpdated(updated: Project) {
    projects = sortProjects(
      projects.map((project) =>
        project.id === updated.id ? updated : project,
      ),
    );
    refreshRunsNow();
  }

  function handleProjectSkillsChanged(skills: ActiveSkill[]) {
    if (view.kind !== 'skills' && view.kind !== 'project') return;
    const projectId = view.projectId;
    projects = projects.map((project) =>
      project.id === projectId ? { ...project, skills } : project,
    );
  }

  function handleProjectAgentsChanged(agents: ProjectAgent[]) {
    if (view.kind !== 'project-agents' && view.kind !== 'project') return;
    const projectId = view.projectId;
    projects = projects.map((project) =>
      project.id === projectId ? { ...project, agents } : project,
    );
  }

  function handleProjectRemoved(id: string) {
    const remaining = projects.filter((project) => project.id !== id);
    projects = remaining;
    refreshRunsNow();
    const referencesRemoved =
      (view.kind === 'project' ||
        view.kind === 'settings' ||
        view.kind === 'usage' ||
        view.kind === 'drift' ||
        view.kind === 'skills' ||
        view.kind === 'project-agents' ||
        view.kind === 'run') &&
      view.projectId === id;
    if (referencesRemoved) {
      const remainingRuns = runs.filter((run) =>
        remaining.some((project) => project.id === run.projectId),
      );
      view = defaultView(remaining, remainingRuns);
    } else if (remaining.length === 0 && view.kind !== 'agents') {
      view = { kind: 'home' };
    }
  }

  function handleBackToProject(projectId: string) {
    addError = null;
    view = { kind: 'project', projectId };
  }

  /** La petición ya está en los borradores: se abre el proyecto con el foco en ella. */
  async function handlePreparedRequest(projectId: string) {
    handleBackToProject(projectId);
    await focusRequestText();
  }

  function handleBackFromRun() {
    if (view.kind === 'run') {
      view = { kind: 'project', projectId: view.projectId };
    }
  }

  function handleOpenProjectSettings() {
    if (view.kind === 'run') {
      addError = null;
      view = {
        kind: 'settings',
        projectId: view.projectId,
        detectOnOpen: false,
      };
    }
  }

  function handleDetectOnOpenConsumed(projectId: string) {
    if (
      view.kind === 'settings' &&
      view.projectId === projectId &&
      view.detectOnOpen
    ) {
      view = { ...view, detectOnOpen: false };
    }
  }
</script>

<div class="app-shell">
  <div
    class="titlebar"
    data-tauri-drag-region
    aria-hidden="true"
    use:inertAttribute={restInert}
  ></div>
  <Sidebar
    {projects}
    {runs}
    activeProjectId={view.kind === 'project' ||
    view.kind === 'settings' ||
    view.kind === 'usage' ||
    view.kind === 'drift' ||
    view.kind === 'skills' ||
    view.kind === 'project-agents'
      ? view.projectId
      : null}
    activeRunId={view.kind === 'run' ? view.runId : null}
    agentsActive={view.kind === 'agents'}
    {adding}
    {narrow}
    open={menuOpen}
    onSelectProject={handleSelectProject}
    onSelectRun={(projectId, runId) => handleOpenRun(projectId, runId)}
    onAddProject={() => void handleAddProject()}
    onCreateProject={handleCreateProject}
    onAgents={handleSelectAgents}
  />

  <main class="content" use:inertAttribute={restInert}>
    {#if narrow}
      <div class="mobile-bar">
        <button
          type="button"
          class="menu-button"
          bind:this={menuButton}
          aria-controls="main-sidebar"
          aria-expanded={menuOpen}
          onclick={() => {
            menuOpen = !menuOpen;
          }}
        >
          Menú
        </button>
        {#if view.kind === 'run'}
          <button type="button" onclick={handleBackFromRun}>
            Volver a {currentProject?.name ?? 'tu proyecto'}
          </button>
        {/if}
      </div>
    {/if}

    {#if addError}
      <p class="notice error app-error" role="alert">{addError}</p>
    {/if}

    <div class="screen-host">
      {#if loading}
        <p class="notice app-status" role="status">Cargando proyectos…</p>
      {:else if loadError}
        <div class="notice error app-status" role="alert">
          <p>{loadError}</p>
          <button type="button" onclick={() => void init()}>
            Reintentar
          </button>
        </div>
      {:else if view.kind === 'new-project'}
        <NewProject
          onCreated={handleProjectCreated}
          onCancel={handleCancelNewProject}
        />
      {:else if view.kind === 'agents'}
        <section class="screen agents-screen" aria-labelledby="agents-title">
          <h1 id="agents-title" tabindex="-1">Agentes y cuentas</h1>
          <AgentPanel />
        </section>
      {:else if view.kind === 'settings' && currentProject}
        <ProjectSettings
          project={currentProject}
          detectOnOpen={view.detectOnOpen}
          onDetectOnOpenConsumed={() =>
            handleDetectOnOpenConsumed(currentProject.id)}
          onBack={() => handleBackToProject(currentProject.id)}
          onSaved={handleProjectUpdated}
          onRemoved={handleProjectRemoved}
        />
      {:else if view.kind === 'usage' && currentProject}
        <ProjectUsage
          project={currentProject}
          onBack={() => handleBackToProject(currentProject.id)}
        />
      {:else if view.kind === 'drift' && currentProject}
        <ProjectDrift
          project={currentProject}
          onBack={() => handleBackToProject(currentProject.id)}
          onPrepared={() => void handlePreparedRequest(currentProject.id)}
        />
      {:else if view.kind === 'skills' && currentProject}
        <ProjectSkills
          project={currentProject}
          onBack={() => handleBackToProject(currentProject.id)}
          onSkillsChanged={handleProjectSkillsChanged}
        />
      {:else if view.kind === 'project-agents' && currentProject}
        <ProjectAgents
          project={currentProject}
          onBack={() => handleBackToProject(currentProject.id)}
          onAgentsChanged={handleProjectAgentsChanged}
        />
      {:else if view.kind === 'run'}
        <RunView
          runId={view.runId}
          projectName={currentProject?.name ?? ''}
          onRunChanged={handleRunChanged}
          onOpenProjectSettings={handleOpenProjectSettings}
          onRunStarted={handleRunStarted}
        />
      {:else if view.kind === 'project' && currentProject}
        <ProjectView
          project={currentProject}
          runs={runs.filter((run) => run.projectId === currentProject.id)}
          {runsLoading}
          {runsError}
          {warnings}
          onOpenRun={(runId) =>
            handleOpenRun(currentProject.id, runId)}
          onRunStarted={(runId) =>
            handleOpenRun(currentProject.id, runId, true)}
          onOpenSettings={() =>
            (view = {
              kind: 'settings',
              projectId: currentProject.id,
              detectOnOpen: false,
            })}
          onOpenUsage={() =>
            (view = { kind: 'usage', projectId: currentProject.id })}
          onOpenDrift={() =>
            (view = { kind: 'drift', projectId: currentProject.id })}
          onOpenSkills={() =>
            (view = { kind: 'skills', projectId: currentProject.id })}
          onOpenAgents={() =>
            (view = { kind: 'project-agents', projectId: currentProject.id })}
          onProjectUpdated={handleProjectUpdated}
        />
      {:else if projects.length === 0}
        <section class="screen welcome" aria-labelledby="welcome-title">
          <img class="welcome-icon" src={icon} alt="" width="96" height="96" />
          <h1 id="welcome-title" tabindex="-1">
            Cambia tus proyectos sin usar la terminal
          </h1>
          <p class="welcome-lead">
            Pide un cambio o cuenta un fallo con tus palabras. Los agentes lo
            preparan en una copia aparte y tú decides antes de que llegue nada a
            tu repositorio.
          </p>
          <ol class="welcome-steps">
            <li>Añades un proyecto git y pides lo que necesitas.</li>
            <li>Lees el plan, en lenguaje llano, y lo apruebas o pides cambios.</li>
            <li>Revisas el resultado y recibes una rama nueva, sin push ni merge.</li>
          </ol>
          <div class="welcome-actions">
            <button
              type="button"
              class="primary"
              onclick={() => void handleAddProject()}
              disabled={adding}
            >
              Añadir proyecto
            </button>
            <button
              type="button"
              onclick={handleCreateProject}
              disabled={adding}
            >
              Crear proyecto
            </button>
          </div>
        </section>
      {:else}
        <section class="screen welcome" aria-labelledby="select-title">
          <h1 id="select-title" tabindex="-1">Selecciona un proyecto</h1>
          <p>
            Elige un proyecto en la barra lateral o añade otro para empezar.
          </p>
        </section>
      {/if}
    </div>
  </main>
</div>

<style>
  .screen-host {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .screen-host > :global(.screen) {
    flex: 1 1 auto;
    min-height: 0;
  }

  .screen-host > :global(.project-view),
  .screen-host > :global(.project-settings),
  .screen-host > :global(.project-usage),
  .screen-host > :global(.project-drift),
  .screen-host > :global(.project-skills),
  .screen-host > :global(.project-agents),
  .screen-host > :global(.run-view) {
    flex: 1 1 auto;
    min-height: 0;
  }

  .mobile-bar {
    display: flex;
    gap: 8px;
    flex: none;
    align-items: center;
    padding: 8px 12px 0;
  }

  .menu-button {
    flex: none;
  }

  .app-error {
    flex: none;
    margin: 8px 12px 0;
  }

  .app-status {
    margin: 16px 24px;
  }

  .agents-screen,
  .welcome {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
  }

  .agents-screen h1,
  .welcome h1 {
    overflow-wrap: anywhere;
  }

  .agents-screen h1:focus-visible,
  .welcome h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .welcome {
    max-width: 62ch;
  }

  .welcome-icon {
    display: block;
    width: 96px;
    height: 96px;
    margin-bottom: 14px;
  }

  .welcome-lead {
    font-family: ui-serif, 'New York', Georgia, serif;
    font-size: 15.5px;
    line-height: 1.6;
    max-width: 62ch;
  }

  .welcome-steps {
    margin: 0 0 18px;
    padding-left: 1.4rem;
  }

  .welcome-steps li {
    margin-bottom: 0.35rem;
  }

  .welcome-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  @media (max-width: 560px) {
    .agents-screen,
    .welcome {
      padding: 16px 14px 20px;
    }
  }
</style>
