<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    listProjects,
    projectBranches,
    startRun,
    toAppError,
    type Depth,
    type ImportedWorkItem,
    type Project,
    type RunSummary,
    type WorkItemProvider,
    type WorkItemsStatus,
  } from './api';
  import WorkItems from './WorkItems.svelte';
  import { otherBranchMentioned } from './branches';
  import {
    clearRequestBranchDraft,
    clearRequestDepthDraft,
    clearRequestDraft,
    clearRequestKindDraft,
    getRequestBranchDraft,
    getRequestDepthDraft,
    getRequestDraft,
    getRequestKindDraft,
    hasRequestDepthDraft,
    setRequestBranchDraft,
    setRequestDepthDraft,
    setRequestDraft,
    setRequestKindDraft,
    type RequestKind,
  } from './drafts';
  import { hasDirtyConfigDraft } from './config';
  import { isWaiting, runGroup, runLine, type RunGroup } from './phases';
  import { relativeTime } from './format';
  import RunDot from './RunDot.svelte';

  type Props = {
    project: Project;
    runs?: RunSummary[];
    runsLoading?: boolean;
    runsError?: string | null;
    warnings?: string[];
    onOpenRun: (runId: string) => void;
    onRunStarted?: (runId: string) => void;
    onOpenSettings: () => void;
    onOpenUsage?: () => void;
    onOpenDrift?: () => void;
    onOpenSkills?: () => void;
    onOpenAgents?: () => void;
    onProjectUpdated?: (project: Project) => void;
  };

  let {
    project,
    runs = [],
    runsLoading = false,
    runsError = null,
    warnings = [],
    onOpenRun,
    onRunStarted,
    onOpenSettings,
    onOpenUsage,
    onOpenDrift,
    onOpenSkills,
    onOpenAgents,
    onProjectUpdated,
  }: Props = $props();

  function azureConnectionFromProject(value: Project): string | null {
    return value.azureDevops
      ? `${value.azureDevops.organization}/${value.azureDevops.project}`
      : null;
  }

  function jiraConnectionFromProject(value: Project): string | null {
    return value.jira ? `${value.jira.site}/${value.jira.projectKey}` : null;
  }

  function defaultRequestDepthFor(value: Project): Depth {
    if (value.fresh === true && !hasRequestDepthDraft(value.id)) return 'full';
    return getRequestDepthDraft(value.id);
  }

  const initialProject = untrack(() => project);
  let requestText = $state(getRequestDraft(initialProject.id));
  let requestKind = $state<RequestKind>(getRequestKindDraft(initialProject.id));
  let requestDepth = $state<Depth>(defaultRequestDepthFor(initialProject));
  // Vacía mientras no se elige otra: vale la de la configuración.
  let chosenBranch = $state(getRequestBranchDraft(initialProject.id));
  let branches = $state<string[]>([]);
  let requestError = $state<string | null>(null);
  let submitting = $state(false);
  let visibleFinished = $state(10);
  let unselectedSkillIds = $state<string[]>([]);
  let unselectedAgentIds = $state<string[]>([]);
  let currentProjectId = initialProject.id;
  let branchesGeneration = 0;
  let destroyed = false;
  let openProvider = $state<WorkItemProvider | null>(null);
  let azureConnection = $state<string | null>(
    azureConnectionFromProject(initialProject),
  );
  let jiraConnection = $state<string | null>(
    jiraConnectionFromProject(initialProject),
  );

  onDestroy(() => {
    destroyed = true;
  });

  onMount(() => {
    void loadBranches(currentProjectId);
  });

  const isFresh = $derived(project.fresh === true);
  const isBug = $derived(!isFresh && requestKind === 'bug');
  const requestLabel = $derived(
    isFresh
      ? '¿Qué quieres construir?'
      : isBug
        ? '¿Qué falla?'
        : '¿Qué quieres cambiar?',
  );
  const requestHelp = $derived(
    isFresh
      ? 'Cuenta qué quieres construir, para quién y qué debe hacer la primera versión. Si tienes decidida la tecnología, dila.'
      : isBug
        ? 'Cuenta qué falla: qué esperabas, qué ocurre y cómo provocarlo.'
        : 'Describe el cambio que quieres.',
  );
  const projectSummary = $derived(
    isFresh
      ? `Rama habitual: ${project.config.baseBranch}. Proyecto nuevo`
      : `Rama habitual: ${project.config.baseBranch}. ${project.config.checks.length} ${project.config.checks.length === 1 ? 'comprobación' : 'comprobaciones'}`,
  );
  const configDirty = $derived(hasDirtyConfigDraft(project));
  const activeSkills = $derived(project.skills ?? []);
  const activeAgents = $derived(project.agents ?? []);

  const GROUPS: RunGroup[] = [
    'Te esperan',
    'En marcha',
    'En pausa',
    'Terminadas',
  ];

  const grouped = $derived.by(() => {
    const buckets = new Map<RunGroup, RunSummary[]>();
    for (const name of GROUPS) buckets.set(name, []);
    for (const run of runs) {
      buckets.get(runGroup(run))?.push(run);
    }
    return GROUPS.map((name) => ({
      name,
      runs: buckets.get(name) ?? [],
    })).filter((group) => group.runs.length > 0);
  });

  const finishedCount = $derived(
    grouped.find((group) => group.name === 'Terminadas')?.runs.length ?? 0,
  );
  const hasMoreFinished = $derived(finishedCount > visibleFinished);

  const branchOptions = $derived([
    ...new Set([project.config.baseBranch, ...branches]),
  ]);
  const requestBranch: string = $derived(
    branchOptions.includes(chosenBranch)
      ? chosenBranch
      : project.config.baseBranch,
  );

  $effect(() => {
    const incoming = project;
    untrack(() => {
      if (incoming.id !== currentProjectId) {
        currentProjectId = incoming.id;
        requestText = getRequestDraft(incoming.id);
        requestKind = getRequestKindDraft(incoming.id);
        requestDepth = defaultRequestDepthFor(incoming);
        chosenBranch = getRequestBranchDraft(incoming.id);
        requestError = null;
        visibleFinished = 10;
        unselectedSkillIds = [];
        unselectedAgentIds = [];
        openProvider = null;
        azureConnection = azureConnectionFromProject(incoming);
        jiraConnection = jiraConnectionFromProject(incoming);
        void loadBranches(incoming.id);
      }
    });
  });

  $effect(() => {
    const target = project.azureDevops;
    const projectId = project.id;
    untrack(() => {
      if (target && projectId === currentProjectId) {
        azureConnection = `${target.organization}/${target.project}`;
      }
    });
  });

  $effect(() => {
    const target = project.jira;
    const projectId = project.id;
    untrack(() => {
      if (target && projectId === currentProjectId) {
        jiraConnection = `${target.site}/${target.projectKey}`;
      }
    });
  });

  async function loadBranches(projectId: string) {
    const generation = ++branchesGeneration;
    branches = [];
    try {
      const result = await projectBranches(projectId);
      if (destroyed || generation !== branchesGeneration) return;
      branches = result.branches;
    } catch {
      // Sin la lista se ofrece solo la de la configuración.
    }
  }

  // La app no cambia de rama por lo que diga el texto: lo avisa antes de empezar.
  const mentionedBranch = $derived(
    isFresh
      ? null
      : otherBranchMentioned(requestText, branchOptions, requestBranch),
  );
  const requestDescribedBy = $derived(
    [
      ...(isFresh ? ['request-project-hint'] : []),
      'request-cmd-hint',
      ...(requestError ? ['request-error'] : []),
    ].join(' '),
  );

  function updateRequest(value: string) {
    requestText = value;
    setRequestDraft(project.id, value);
  }

  function updateKind(value: RequestKind) {
    requestKind = value;
    setRequestKindDraft(project.id, value);
  }

  function updateDepth(value: Depth) {
    requestDepth = value;
    setRequestDepthDraft(project.id, value);
  }

  function updateBranch(value: string) {
    chosenBranch = value === project.config.baseBranch ? '' : value;
    setRequestBranchDraft(project.id, chosenBranch);
  }

  async function refreshProjectAfterWorkItemsChange() {
    if (!onProjectUpdated) return;
    try {
      const list = await listProjects();
      const updated = list.find((item) => item.id === project.id);
      if (updated) onProjectUpdated(updated);
    } catch {
      // El panel ya refleja el estado local de la conexión.
    }
  }

  function handleWorkItemsStatus(
    provider: WorkItemProvider,
    next: WorkItemsStatus,
  ) {
    const label = next.configured?.label ?? null;
    if (provider === 'azuredevops') azureConnection = label;
    else jiraConnection = label;
    void refreshProjectAfterWorkItemsChange();
  }

  function toggleProvider(provider: WorkItemProvider) {
    openProvider = openProvider === provider ? null : provider;
  }

  function closeProvider(provider: WorkItemProvider) {
    if (openProvider === provider) openProvider = null;
  }

  async function applyImportedWorkItem(imported: ImportedWorkItem) {
    requestText = imported.requestText;
    setRequestDraft(project.id, imported.requestText);
    if (!isFresh) {
      const kind: RequestKind =
        imported.item.suggestedKind === 'bug' ? 'bug' : 'change';
      requestKind = kind;
      setRequestKindDraft(project.id, kind);
    }
    openProvider = null;
    await tick();
    document.querySelector<HTMLTextAreaElement>('#request-text')?.focus();
  }

  function isSkillSelected(id: string): boolean {
    return !unselectedSkillIds.includes(id);
  }

  function toggleSkill(id: string, checked: boolean) {
    if (checked) {
      unselectedSkillIds = unselectedSkillIds.filter((item) => item !== id);
    } else if (!unselectedSkillIds.includes(id)) {
      unselectedSkillIds = [...unselectedSkillIds, id];
    }
  }

  function selectedSkillsPayload(): string[] | null {
    if (activeSkills.length === 0) return null;
    const selected = activeSkills
      .filter((skill) => isSkillSelected(skill.id))
      .map((skill) => skill.id);
    return selected.length === activeSkills.length ? null : selected;
  }

  function isAgentSelected(id: string): boolean {
    return !unselectedAgentIds.includes(id);
  }

  function toggleAgent(id: string, checked: boolean) {
    if (checked) {
      unselectedAgentIds = unselectedAgentIds.filter((item) => item !== id);
    } else if (!unselectedAgentIds.includes(id)) {
      unselectedAgentIds = [...unselectedAgentIds, id];
    }
  }

  function selectedAgentsPayload(): string[] | null {
    if (activeAgents.length === 0) return null;
    const selected = activeAgents
      .filter((agent) => isAgentSelected(agent.id))
      .map((agent) => agent.id);
    return selected.length === activeAgents.length ? null : selected;
  }

  async function submitRequest() {
    if (submitting) return;
    if (requestText.trim() === '') return;
    submitting = true;
    requestError = null;
    // El usuario puede cambiar de proyecto mientras se envía.
    const projectId = project.id;
    const fresh = isFresh;
    const kind: RequestKind | 'project' = fresh ? 'project' : requestKind;
    const depth: Depth = kind === 'bug' ? 'quick' : requestDepth;
    const baseBranch =
      fresh || requestBranch === project.config.baseBranch
        ? null
        : requestBranch;
    const skills = selectedSkillsPayload();
    const agents = selectedAgentsPayload();
    try {
      const runId = await startRun(
        projectId,
        requestText.trim(),
        kind,
        depth,
        baseBranch,
        skills,
        agents,
      );
      clearRequestDraft(projectId);
      clearRequestKindDraft(projectId);
      clearRequestDepthDraft(projectId);
      clearRequestBranchDraft(projectId);
      if (destroyed || projectId !== project.id) return;
      requestText = '';
      requestKind = 'change';
      requestDepth = 'quick';
      chosenBranch = '';
      unselectedSkillIds = [];
      unselectedAgentIds = [];
      if (onRunStarted) onRunStarted(runId);
      else onOpenRun(runId);
    } catch (error) {
      if (projectId === project.id) requestError = toAppError(error).message;
    } finally {
      submitting = false;
    }
  }

  function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    void submitRequest();
  }

  function handleRequestKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && event.metaKey) {
      event.preventDefault();
      void submitRequest();
    }
  }

  function kindLabel(run: RunSummary): string {
    return run.kind === 'project'
      ? 'Proyecto nuevo'
      : run.kind === 'bug'
        ? 'Bug'
        : 'Cambio';
  }

  function displayedRuns(group: { name: RunGroup; runs: RunSummary[] }) {
    if (group.name !== 'Terminadas') return group.runs;
    return group.runs.slice(0, visibleFinished);
  }
</script>

<section class="project-view" aria-labelledby="project-title">
  <header class="project-head">
    <div class="project-heading">
      <h1 id="project-title" tabindex="-1">{project.name}</h1>
      <p class="repo-path" title={project.config.repo}>{project.config.repo}</p>
      <p class="project-summary">{projectSummary}</p>
    </div>
    <div class="head-actions">
      <button type="button" onclick={() => onOpenDrift?.()}>
        Especificaciones
      </button>
      <button type="button" onclick={() => onOpenSkills?.()}>Skills</button>
      <button type="button" onclick={() => onOpenAgents?.()}>Agentes</button>
      <button type="button" onclick={() => onOpenUsage?.()}>Uso</button>
      <button type="button" onclick={onOpenSettings}>Configuración</button>
    </div>
  </header>

  <form class="request-card" onsubmit={handleSubmit}>
    <div class="request-import-bar">
      <button
        type="button"
        aria-expanded={openProvider === 'azuredevops'}
        onclick={() => toggleProvider('azuredevops')}
      >
        {openProvider === 'azuredevops'
          ? 'Cerrar Azure DevOps'
          : 'Importar de Azure DevOps'}
      </button>
      {#if azureConnection}
        <span class="provider-target muted">{azureConnection}</span>
      {/if}
      <button
        type="button"
        aria-expanded={openProvider === 'jira'}
        onclick={() => toggleProvider('jira')}
      >
        {openProvider === 'jira' ? 'Cerrar Jira' : 'Importar de Jira'}
      </button>
      {#if jiraConnection}
        <span class="provider-target muted">{jiraConnection}</span>
      {/if}
    </div>
    {#if openProvider}
      {@const activeProvider = openProvider}
      {#key activeProvider}
        <WorkItems
          provider={activeProvider}
          {project}
          currentDraft={requestText}
          onImport={applyImportedWorkItem}
          onStatusChange={(next) =>
            handleWorkItemsStatus(activeProvider, next)}
          onClose={() => closeProvider(activeProvider)}
        />
      {/key}
    {/if}
    <label class="visually-hidden" for="request-text">{requestLabel}</label>
    <textarea
      id="request-text"
      class="request-input"
      bind:value={requestText}
      placeholder={requestHelp}
      oninput={(event) => updateRequest(event.currentTarget.value)}
      onkeydown={handleRequestKeydown}
      aria-describedby={requestDescribedBy}
    ></textarea>
    {#if isFresh}
      <p id="request-project-hint" class="hint">
        Propondrá la tecnología, la estructura y los comandos. No se ejecuta
        nada hasta que lo apruebes.
      </p>
    {/if}
    {#if mentionedBranch}
      <div class="notice warning branch-mismatch" role="status">
        <p>
          Tu petición nombra la rama <strong>{mentionedBranch}</strong>, pero
          partirá de <strong>{requestBranch}</strong>.
        </p>
        <button type="button" onclick={() => updateBranch(mentionedBranch)}>
          Partir de la que nombras
        </button>
      </div>
    {/if}
    {#if requestError}
      <p id="request-error" class="notice error request-error" role="alert">
        {requestError}
      </p>
    {/if}
    {#if activeSkills.length > 0}
      <fieldset class="request-skills">
        <legend>Skills</legend>
        <div class="request-skills-list">
          {#each activeSkills as skill (skill.id)}
            <label class="skill-choice">
              <input
                type="checkbox"
                checked={isSkillSelected(skill.id)}
                disabled={submitting}
                onchange={(event) =>
                  toggleSkill(skill.id, event.currentTarget.checked)}
              />
              <span>{skill.name}</span>
            </label>
          {/each}
        </div>
      </fieldset>
    {/if}
    {#if activeAgents.length > 0}
      <fieldset class="request-skills">
        <legend>Agentes</legend>
        <div class="request-skills-list">
          {#each activeAgents as agent (agent.id)}
            <label class="skill-choice">
              <input
                type="checkbox"
                checked={isAgentSelected(agent.id)}
                disabled={submitting}
                onchange={(event) =>
                  toggleAgent(agent.id, event.currentTarget.checked)}
              />
              <span>{agent.name}</span>
            </label>
          {/each}
        </div>
      </fieldset>
    {/if}
    <div class="request-footer">
      {#if !isFresh}
        <fieldset class="request-kind">
          <legend class="visually-hidden">Tipo de petición</legend>
          <label class="kind-option" class:selected={requestKind === 'change'}>
            <input
              type="radio"
              name="request-kind"
              value="change"
              checked={requestKind === 'change'}
              onchange={() => updateKind('change')}
            />
            <span>Cambio</span>
          </label>
          <label class="kind-option" class:selected={requestKind === 'bug'}>
            <input
              type="radio"
              name="request-kind"
              value="bug"
              checked={requestKind === 'bug'}
              onchange={() => updateKind('bug')}
            />
            <span>Bug</span>
          </label>
        </fieldset>
      {/if}
      {#if !isBug}
        <fieldset class="request-kind">
          <legend class="visually-hidden">Revisión</legend>
          <span class="group-label" aria-hidden="true">Revisión</span>
          <label class="kind-option" class:selected={requestDepth === 'quick'}>
            <input
              type="radio"
              name="request-depth"
              value="quick"
              checked={requestDepth === 'quick'}
              onchange={() => updateDepth('quick')}
              aria-describedby="request-depth-hint"
            />
            <span>Rápida</span>
          </label>
          <label class="kind-option" class:selected={requestDepth === 'full'}>
            <input
              type="radio"
              name="request-depth"
              value="full"
              checked={requestDepth === 'full'}
              onchange={() => updateDepth('full')}
              aria-describedby="request-depth-hint"
            />
            <span>Completa</span>
          </label>
        </fieldset>
      {/if}
      {#if !isFresh}
        <label class="branch-field" for="request-branch">
          <span>Partir de</span>
          <select
            id="request-branch"
            title={requestBranch}
            value={requestBranch}
            onchange={(event) => updateBranch(event.currentTarget.value)}
          >
            {#each branchOptions as branch (branch)}
              <option value={branch}>{branch}</option>
            {/each}
          </select>
        </label>
      {/if}
      <span id="request-cmd-hint" class="cmd-hint">Cmd+Intro</span>
      <button
        type="submit"
        class="primary start-button"
        disabled={submitting || requestText.trim() === ''}
      >
        Empezar
      </button>
    </div>
    {#if !isBug}
      <p id="request-depth-hint" class="depth-hint">
        {requestDepth === 'full'
          ? 'Primero decides el alcance; después, cuatro revisores. Para cambios grandes.'
          : 'Una propuesta y dos revisores.'}
      </p>
    {/if}
  </form>

  {#if configDirty || (!isFresh && project.config.checks.length === 0)}
    <div class="project-notices">
      {#if configDirty}
        <p class="notice warning" role="status">
          Hay cambios de configuración sin guardar: no se usarán.
        </p>
      {/if}
      {#if !isFresh && project.config.checks.length === 0}
        <p class="notice warning" role="status">
          Este proyecto no tiene comprobaciones: el cambio no se verificará.
        </p>
      {/if}
      <button type="button" class="open-settings" onclick={onOpenSettings}>
        Abrir configuración
      </button>
    </div>
  {/if}

  <section class="runs-section" aria-labelledby="runs-title">
    <h2 id="runs-title" class="visually-hidden">Ejecuciones</h2>
    {#if runsLoading && runs.length === 0}
      <p class="notice" role="status">Cargando ejecuciones…</p>
    {/if}
    {#if runsError}
      <p class="notice error" role="alert">{runsError}</p>
    {/if}
    {#if warnings.length > 0}
      <div class="notice warning" role="status">
        <p>Hay ejecuciones que no se pueden leer:</p>
        <ul>
          {#each warnings as warning}
            <li>{warning}</li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if !runsLoading && runs.length === 0}
      <p class="empty-runs muted">Aquí verás lo que pidas.</p>
    {/if}
    {#each grouped as group (group.name)}
      <div class="run-group" class:waiting={group.name === 'Te esperan'}>
        <h3 class="group-title">{group.name}</h3>
        <ul class="run-list">
          {#each displayedRuns(group) as run (run.id)}
            <li class="run-row">
              <button
                type="button"
                class="run-open"
                onclick={() => onOpenRun(run.id)}
              >
                <RunDot
                  phase={run.phase}
                  working={run.working}
                  taskCount={run.taskCount}
                  stopped={run.stopped}
                />
                <span class="run-text">
                  <span class="run-title">{run.title || run.request}</span>
                  <span class="run-meta">
                    <span class="run-line">{runLine(run)}</span>
                    <span>{kindLabel(run)}, pedido {relativeTime(run.createdAt)}</span>
                  </span>
                </span>
              </button>
              {#if isWaiting(run)}
                <button
                  type="button"
                  class="review-button"
                  onclick={() => onOpenRun(run.id)}
                >
                  Revisar
                </button>
              {/if}
            </li>
          {/each}
        </ul>
        {#if group.name === 'Terminadas' && hasMoreFinished}
          <button
            type="button"
            class="more-button"
            onclick={() => {
              visibleFinished += 10;
            }}
          >
            Ver más
          </button>
        {/if}
      </div>
    {/each}
  </section>
</section>

<style>
  .project-view {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
  }

  .project-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
    margin-bottom: 14px;
  }

  .project-heading {
    flex: 1 1 220px;
    min-width: 0;
  }

  .project-heading h1 {
    margin: 0 0 3px;
    overflow-wrap: anywhere;
  }

  .project-heading h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .repo-path,
  .project-summary {
    margin: 0;
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .repo-path {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .project-summary {
    margin-top: 1px;
  }

  .head-actions {
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    min-width: 0;
    max-width: 100%;
    justify-content: flex-end;
    gap: 8px;
  }

  .request-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    margin: 0 0 18px;
    padding: 14px 16px 12px;
    border: 1px solid var(--linea);
    border-radius: 14px;
    background: var(--hoja);
  }

  .request-import-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--linea);
  }

  .request-import-bar button {
    min-width: 0;
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .provider-target {
    min-width: 0;
    max-width: 100%;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .request-card :global(.work-items-panel) {
    margin-bottom: 2px;
  }

  .request-input {
    width: 100%;
    min-width: 0;
    min-height: 72px;
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    color: var(--tinta);
    font: inherit;
    font-size: 15px;
    line-height: 1.5;
    resize: vertical;
  }

  .request-input:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 4px;
  }

  .request-input::placeholder {
    color: var(--tenue);
  }

  .request-error {
    margin: 0;
  }

  .request-skills {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .request-skills legend {
    margin-bottom: 2px;
    padding: 0;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .request-skills-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    min-width: 0;
  }

  .skill-choice {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    font-size: 13px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .skill-choice input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .request-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .request-kind {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 2px;
    margin: 0;
    padding: 2px;
    border: 0;
    border-radius: 8px;
    background: var(--lienzo);
  }

  .kind-option {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--tenue);
    font-size: 13px;
    cursor: pointer;
  }

  .kind-option.selected {
    border-color: var(--linea);
    background: var(--hoja);
    color: var(--tinta);
    font-weight: 600;
  }

  .kind-option input {
    position: absolute;
    width: 1px;
    height: 1px;
    min-height: 0;
    margin: 0;
    opacity: 0;
  }

  .kind-option:has(input:focus-visible) {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .group-label {
    padding: 0 6px;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .branch-mismatch {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }

  .branch-mismatch p {
    flex: 1 1 16rem;
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .branch-field {
    display: grid;
    flex: 0 1 auto;
    grid-template-columns: auto minmax(0, 14rem);
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .branch-field > span {
    white-space: nowrap;
  }

  .branch-field select {
    width: 100%;
    min-width: 0;
    min-height: 30px;
    padding: 0.2rem 1.7rem 0.2rem 0.5rem;
    font-size: 13px;
    text-overflow: ellipsis;
  }

  .depth-hint {
    margin: 0;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .cmd-hint {
    flex: 1 0 auto;
    white-space: nowrap;
    color: var(--tenue);
    font-size: 12.5px;
    text-align: right;
  }

  .start-button {
    flex: none;
  }

  .project-notices {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    margin: 0 0 18px;
  }

  .project-notices .notice {
    width: 100%;
    margin: 0;
  }

  .runs-section {
    min-width: 0;
  }

  .empty-runs {
    margin: 0;
  }

  .run-group {
    min-width: 0;
  }

  .run-group + .run-group {
    margin-top: 18px;
  }

  .group-title {
    margin: 0 0 4px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
    color: var(--tinta);
  }

  .run-group.waiting .group-title {
    color: var(--turno);
  }

  .run-list {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .run-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 9px 2px;
    border-top: 1px solid var(--linea);
  }

  .run-open {
    display: flex;
    flex: 1;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
    padding: 2px 0;
    border: 1px solid transparent;
    background: transparent;
    text-align: left;
    font-weight: 400;
  }

  .run-open :global(.run-dot) {
    margin-top: 7px;
  }

  .run-line {
    color: var(--tinta);
  }

  .run-open:hover:not(:disabled) {
    background: transparent;
  }

  .run-open:hover .run-title {
    text-decoration: underline;
  }

  .run-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .run-title {
    display: block;
    min-width: 0;
    color: var(--tinta);
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .run-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 14px;
    min-width: 0;
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .review-button,
  .more-button {
    flex: none;
  }

  .more-button {
    margin-top: 8px;
  }

  @media (max-width: 560px) {
    .project-view {
      padding: 16px 14px 20px;
    }

    .project-heading {
      flex-basis: 100%;
    }

    .head-actions {
      justify-content: flex-start;
    }

    .cmd-hint {
      display: none;
    }
  }
</style>
