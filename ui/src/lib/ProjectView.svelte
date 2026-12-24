<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    listRuns,
    startRun,
    toAppError,
    type Project,
    type RunSummary,
  } from './api';
  import {
    clearRequestDraft,
    clearRequestKindDraft,
    getRequestDraft,
    getRequestKindDraft,
    setRequestDraft,
    setRequestKindDraft,
    type RequestKind,
  } from './drafts';
  import { runStatusText } from './phases';
  import { hasDirtyConfigDraft } from './config';
  import ProjectSettings from './ProjectSettings.svelte';

  type Props = {
    project: Project;
    openSettingsInitially?: boolean;
    detectOnOpen?: boolean;
    onDetectOnOpenConsumed?: () => void;
    onOpenRun: (runId: string) => void;
    onProjectUpdated: (project: Project) => void;
    onProjectRemoved: (id: string) => void;
  };

  let {
    project,
    openSettingsInitially = false,
    detectOnOpen = false,
    onDetectOnOpenConsumed,
    onOpenRun,
    onProjectUpdated,
    onProjectRemoved,
  }: Props = $props();

  const initialProject = untrack(() => project);
  const initiallyOpen = untrack(() => openSettingsInitially);
  let settingsOpen = $state(initiallyOpen);
  let settingsSection = $state<HTMLElement>();
  let configDirty = $state(hasDirtyConfigDraft(initialProject));
  let pendingDetect = $state(untrack(() => detectOnOpen));
  let requestText = $state(getRequestDraft(initialProject.id));
  let requestKind = $state<RequestKind>(getRequestKindDraft(initialProject.id));
  let requestError = $state<string | null>(null);
  let submitting = $state(false);

  const isBug = $derived(requestKind === 'bug');
  const requestLabel = $derived(
    isBug ? '¿Qué falla?' : '¿Qué quieres cambiar?',
  );
  const requestHelp = $derived(
    isBug
      ? 'Di qué esperabas, qué ocurre y cómo provocarlo. Pulsa Cmd+Intro para empezar.'
      : 'Describe el cambio que quieres. Pulsa Cmd+Intro para empezar.',
  );

  let runs = $state<RunSummary[]>([]);
  let warnings = $state<string[]>([]);
  let runsLoading = $state(true);
  let runsError = $state<string | null>(null);

  let currentProjectId = initialProject.id;
  let generation = 0;
  let inFlightGeneration: number | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let destroyed = false;

  function clearTimer() {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  }

  function scheduleRefresh(projectGeneration: number, projectId: string) {
    clearTimer();
    if (destroyed || projectGeneration !== generation) return;
    if (!runs.some((run) => run.working)) return;
    timer = setTimeout(() => {
      timer = null;
      void refreshRuns(projectGeneration, projectId);
    }, 3000);
  }

  async function refreshRuns(projectGeneration: number, projectId: string) {
    if (
      destroyed ||
      projectGeneration !== generation ||
      inFlightGeneration === projectGeneration
    ) {
      return;
    }
    inFlightGeneration = projectGeneration;
    try {
      const result = await listRuns(projectId);
      if (destroyed || projectGeneration !== generation) return;
      runs = result.items;
      warnings = result.warnings;
      runsError = null;
      runsLoading = false;
    } catch (error) {
      if (destroyed || projectGeneration !== generation) return;
      runsLoading = false;
      runsError = toAppError(error).message;
    } finally {
      if (inFlightGeneration === projectGeneration) {
        inFlightGeneration = null;
      }
      if (!destroyed && projectGeneration === generation) {
        scheduleRefresh(projectGeneration, projectId);
      }
    }
  }

  function startForProject(projectId: string) {
    currentProjectId = projectId;
    generation += 1;
    inFlightGeneration = null;
    clearTimer();
    runs = [];
    warnings = [];
    runsError = null;
    runsLoading = true;
    requestText = getRequestDraft(projectId);
    requestKind = getRequestKindDraft(projectId);
    requestError = null;
    void showProject(generation, projectId, openSettingsInitially);
  }

  onMount(() => {
    destroyed = false;
    startForProject(project.id);
    return () => {
      destroyed = true;
      generation += 1;
      clearTimer();
    };
  });

  $effect(() => {
    const incoming = project;
    const initiallyOpen = openSettingsInitially;
    untrack(() => {
      if (incoming.id !== currentProjectId) {
        settingsOpen = initiallyOpen;
        startForProject(incoming.id);
      }
      configDirty = hasDirtyConfigDraft(incoming);
    });
  });

  function updateRequest(value: string) {
    requestText = value;
    setRequestDraft(project.id, value);
  }

  function updateKind(value: RequestKind) {
    requestKind = value;
    setRequestKindDraft(project.id, value);
  }

  async function submitRequest() {
    if (submitting) return;
    if (requestText.trim() === '') return;
    submitting = true;
    requestError = null;
    // El usuario puede cambiar de proyecto mientras se envía.
    const projectId = project.id;
    const kind = requestKind;
    try {
      const runId = await startRun(projectId, requestText.trim(), kind);
      clearRequestDraft(projectId);
      clearRequestKindDraft(projectId);
      if (destroyed || projectId !== project.id) return;
      requestText = '';
      requestKind = 'change';
      onOpenRun(runId);
    } catch (error) {
      if (projectId === project.id) requestError = toAppError(error).message;
    } finally {
      submitting = false;
    }
  }

  /** Al abrir ya desplegada (alta, enlace desde una ejecución), queda a la vista. */
  async function showProject(
    projectGeneration: number,
    projectId: string,
    revealSettings: boolean,
  ) {
    // Después de cargar la lista, que está encima y desplazaría la configuración.
    await refreshRuns(projectGeneration, projectId);
    if (!revealSettings) return;
    await tick();
    if (destroyed || projectGeneration !== generation) return;
    settingsSection?.scrollIntoView?.({ block: 'start' });
  }

  function handleDetectConsumed() {
    pendingDetect = false;
    onDetectOnOpenConsumed?.();
  }

  let lastDetectOnOpen = untrack(() => detectOnOpen);
  $effect(() => {
    const shouldDetect = detectOnOpen;
    untrack(() => {
      if (shouldDetect && !lastDetectOnOpen) pendingDetect = true;
      if (!shouldDetect) pendingDetect = false;
      lastDetectOnOpen = shouldDetect;
    });
  });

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
</script>

<section class="project-view" aria-labelledby="project-title">
  <header class="project-header">
    <h1 id="project-title">{project.name}</h1>
    <p class="muted repo-path">{project.config.repo}</p>
  </header>

  <form class="request-form" onsubmit={handleSubmit}>
    <fieldset class="request-kind">
      <legend>Tipo de petición</legend>
      <label class="kind-option">
        <input
          type="radio"
          name="request-kind"
          value="change"
          checked={requestKind === 'change'}
          onchange={() => updateKind('change')}
        />
        Cambio
      </label>
      <label class="kind-option">
        <input
          type="radio"
          name="request-kind"
          value="bug"
          checked={requestKind === 'bug'}
          onchange={() => updateKind('bug')}
        />
        Bug
      </label>
    </fieldset>
    <div class="field">
      <label for="request-text">{requestLabel}</label>
      <textarea
        id="request-text"
        bind:value={requestText}
        oninput={(event) => updateRequest(event.currentTarget.value)}
        onkeydown={handleRequestKeydown}
        aria-describedby="request-help"
      ></textarea>
      <p id="request-help" class="hint">{requestHelp}</p>
    </div>
    {#if requestError}
      <p class="notice error" role="alert">{requestError}</p>
    {/if}
    <div class="request-actions">
      {#if configDirty}
        <p class="notice warning" role="status">
          Hay cambios de configuración sin guardar: no se usarán.
        </p>
      {/if}
      {#if project.config.checks.length === 0}
        <p class="notice warning" role="status">
          Este proyecto no tiene comprobaciones: el cambio no se verificará.
        </p>
      {/if}
      <button
        type="submit"
        class="primary"
        disabled={submitting || requestText.trim() === ''}
      >
        Empezar
      </button>
    </div>
  </form>

  <section aria-labelledby="runs-title">
    <h2 id="runs-title">Ejecuciones</h2>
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
      <p class="muted">Todavía no hay ejecuciones en este proyecto.</p>
    {/if}
    {#if runs.length > 0}
      <ul class="run-list">
        {#each runs as run (run.id)}
          <li>
            <button
              type="button"
              class="run-item"
              onclick={() => onOpenRun(run.id)}
            >
              <span class="run-title">{run.title || run.request}</span>
              <span class="run-status">
                {run.kind === 'bug'
                  ? `Bug · ${runStatusText(run.phase, run.working)}`
                  : runStatusText(run.phase, run.working)}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section
    class="settings-section"
    aria-label="Configuración"
    bind:this={settingsSection}
  >
    <button
      type="button"
      class="disclosure"
      aria-expanded={settingsOpen}
      aria-controls="project-settings-panel"
      onclick={() => {
        settingsOpen = !settingsOpen;
      }}
    >
      Configuración
    </button>
    {#if settingsOpen}
      <div id="project-settings-panel" class="settings-panel">
        <ProjectSettings
          {project}
          detectOnOpen={pendingDetect}
          onDetectOnOpenConsumed={handleDetectConsumed}
          onConfigDirtyChange={(dirty) => {
            configDirty = dirty;
          }}
          onSaved={onProjectUpdated}
          onRemoved={onProjectRemoved}
        />
      </div>
    {/if}
  </section>
</section>

<style>
  .project-view {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    min-width: 0;
  }

  .project-header {
    min-width: 0;
  }

  .project-header h1 {
    margin-bottom: 0.25rem;
    overflow-wrap: anywhere;
  }

  .repo-path {
    margin: 0;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
    overflow-wrap: anywhere;
  }

  .request-form {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    min-width: 0;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .request-actions .notice {
    margin: 0;
  }

  .request-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.75rem;
    min-width: 0;
  }

  .request-kind {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .request-kind > legend {
    margin-bottom: 0.35rem;
    padding: 0;
    font-weight: 600;
  }

  .kind-option {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    cursor: pointer;
  }

  .kind-option input {
    width: auto;
    min-width: 0;
    margin: 0;
    padding: 0;
  }

  .run-list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .run-item {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.15rem;
    width: 100%;
    padding: 0.75rem 0.9rem;
    text-align: left;
  }

  .run-title {
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .run-status {
    color: var(--muted);
    font-weight: 400;
    font-size: 0.9rem;
  }

  .settings-section {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    min-width: 0;
  }

  .disclosure {
    align-self: flex-start;
  }

  .settings-panel {
    min-width: 0;
  }
</style>
