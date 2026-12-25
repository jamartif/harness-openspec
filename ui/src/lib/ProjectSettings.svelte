<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    checkDocuments,
    pickFolder,
    projectBranches,
    removeProject,
    suggestCommands,
    toAppError,
    updateProject,
    type DocumentsReport,
    type ModelChoice,
    type Models,
    type Project,
  } from './api';
  import {
    clearProjectDraft,
    clearProjectDrafts,
    setProjectDraft,
  } from './drafts';
  import {
    CONFIG_DRAFT_FIELD,
    cloneChecks,
    cloneModels,
    formFromProject,
    formSignature,
    formTokenLimit,
    projectSignature,
    readConfigDraft,
    secondsFromMinutes,
    type ConfigFormState,
  } from './config';
  import { knownFix } from './checkFix';
  import { normalizeEffort } from './effort';
  import { mergeSuggestions } from './suggestions';
  import { unreadableReasonText } from './knowledge';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import DecisionBar from './DecisionBar.svelte';
  import ModelFields from './ModelFields.svelte';
  import EscalationFields from './EscalationFields.svelte';

  type Props = {
    project: Project;
    detectOnOpen?: boolean;
    onDetectOnOpenConsumed?: () => void;
    onConfigDirtyChange?: (dirty: boolean) => void;
    onBack?: () => void;
    onSaved?: (project: Project) => void;
    onRemoved?: (id: string) => void;
  };

  let {
    project,
    detectOnOpen = false,
    onDetectOnOpenConsumed,
    onConfigDirtyChange,
    onBack,
    onSaved,
    onRemoved,
  }: Props = $props();

  const MODEL_ROLES = [
    { key: 'drafter', label: 'Redactar', role: 'redactar' },
    { key: 'reviewer', label: 'Revisar', role: 'revisar' },
    { key: 'implementer', label: 'Implementar', role: 'implementar' },
  ] as const satisfies ReadonlyArray<{
    key: 'drafter' | 'reviewer' | 'implementer';
    label: string;
    role: 'redactar' | 'revisar' | 'implementar';
  }>;

  const initialProject = untrack(() => project);
  const initialDraft = readConfigDraft(initialProject.id);
  let form = $state<ConfigFormState>(
    initialDraft ?? formFromProject(initialProject),
  );
  let formVersion = $state(0);
  let savedSignature = $state(projectSignature(initialProject));
  let knownProject = initialProject;
  let destroyed = false;

  const dirty = $derived(formSignature(form) !== savedSignature);

  let fieldErrors = $state<Record<string, string>>({});
  let formError = $state<string | null>(null);
  let savedNotice = $state(false);
  let saving = $state(false);

  let branches = $state<string[]>([]);
  let branchesLoaded = $state(false);
  let branchesLoading = $state(true);
  let branchesError = $state<string | null>(null);
  let branchesGeneration = 0;

  let scrollElement = $state<HTMLDivElement>();
  let confirmingRemove = $state(false);
  let removeError = $state<string | null>(null);
  let removing = $state(false);

  let detecting = $state(false);
  let detectNotice = $state<'detected' | 'none' | 'empty' | null>(null);
  let detectError = $state<string | null>(null);
  let detectionGeneration = 0;
  let autoDetectConsumed = false;

  let pickingFolder = $state(false);
  let checkingDocuments = $state(false);
  let documentsReport = $state<DocumentsReport | null>(null);
  let documentsError = $state<string | null>(null);
  let documentsGeneration = 0;

  const branchOptions = $derived.by(() => {
    const options = [...branches];
    if (form.baseBranch && !options.includes(form.baseBranch)) {
      options.push(form.baseBranch);
    }
    return options;
  });

  const savedBranchMissing = $derived(
    branchesLoaded &&
      form.baseBranch !== '' &&
      !branches.includes(form.baseBranch),
  );

  async function loadBranches(projectId: string) {
    const generation = ++branchesGeneration;
    branches = [];
    branchesLoaded = false;
    branchesLoading = true;
    branchesError = null;
    try {
      const result = await projectBranches(projectId);
      if (destroyed || generation !== branchesGeneration) return;
      branches = result.branches;
      branchesLoaded = true;
    } catch (error) {
      if (destroyed || generation !== branchesGeneration) return;
      branchesError = toAppError(error).message;
    } finally {
      if (!destroyed && generation === branchesGeneration) {
        branchesLoading = false;
      }
    }
  }

  async function detectCommands() {
    if (detecting) return;
    detecting = true;
    detectError = null;
    detectNotice = null;
    const projectId = project.id;
    const generation = ++detectionGeneration;
    try {
      const suggestion = await suggestCommands(projectId);
      if (
        destroyed ||
        projectId !== project.id ||
        generation !== detectionGeneration
      ) {
        return;
      }
      const result = mergeSuggestions(form, suggestion);
      if (result.added > 0) {
        form.setup = result.setup;
        form.checks = result.checks;
        fieldErrors = {};
      }
      if (result.offered === 0) {
        detectNotice = 'empty';
      } else if (result.added === 0) {
        detectNotice = 'none';
      } else {
        detectNotice = 'detected';
      }
    } catch (error) {
      if (
        destroyed ||
        projectId !== project.id ||
        generation !== detectionGeneration
      ) {
        return;
      }
      detectError = toAppError(error).message;
    } finally {
      if (!destroyed && generation === detectionGeneration) {
        detecting = false;
      }
    }
  }

  function resetDocumentCheck() {
    documentsGeneration += 1;
    checkingDocuments = false;
    documentsReport = null;
    documentsError = null;
  }

  async function pickDocumentFolder() {
    if (pickingFolder) return;
    pickingFolder = true;
    const projectId = project.id;
    try {
      const path = await pickFolder();
      if (destroyed || projectId !== project.id) return;
      if (path === null) return;
      if (form.documents.includes(path)) return;
      fieldErrors = {};
      form.documents = [...form.documents, path];
      resetDocumentCheck();
    } catch (error) {
      if (destroyed || projectId !== project.id) return;
      documentsError = toAppError(error).message;
    } finally {
      if (!destroyed && projectId === project.id) {
        pickingFolder = false;
      }
    }
  }

  async function checkProjectDocuments() {
    if (checkingDocuments) return;
    checkingDocuments = true;
    fieldErrors = {};
    documentsError = null;
    documentsReport = null;
    const projectId = project.id;
    const generation = ++documentsGeneration;
    try {
      const report = await checkDocuments(
        [...form.documents],
        [...form.documentExclusions],
      );
      if (
        destroyed ||
        projectId !== project.id ||
        generation !== documentsGeneration
      ) {
        return;
      }
      documentsReport = report;
    } catch (error) {
      if (
        destroyed ||
        projectId !== project.id ||
        generation !== documentsGeneration
      ) {
        return;
      }
      const appError = toAppError(error);
      documentsError = appError.message;
      fieldErrors = appError.fields ?? {};
    } finally {
      if (!destroyed && generation === documentsGeneration) {
        checkingDocuments = false;
      }
    }
  }

  function removeDocument(index: number) {
    fieldErrors = {};
    form.documents = form.documents.filter(
      (_, position) => position !== index,
    );
    resetDocumentCheck();
  }

  function addExclusion() {
    fieldErrors = {};
    form.documentExclusions = [...form.documentExclusions, ''];
    resetDocumentCheck();
  }

  function removeExclusion(index: number) {
    fieldErrors = {};
    form.documentExclusions = form.documentExclusions.filter(
      (_, position) => position !== index,
    );
    resetDocumentCheck();
  }

  function updateExclusion(index: number, value: string) {
    form.documentExclusions[index] = value;
    resetDocumentCheck();
  }

  onMount(() => {
    destroyed = false;
    void loadBranches(project.id);
  });

  onDestroy(() => {
    destroyed = true;
    branchesGeneration += 1;
    detectionGeneration += 1;
    documentsGeneration += 1;
    pickingFolder = false;
  });

  $effect(() => {
    const incoming = project;
    untrack(() => {
      if (incoming === knownProject) return;
      const previous = knownProject;
      const wasDirty = formSignature(form) !== savedSignature;
      knownProject = incoming;
      savedSignature = projectSignature(incoming);
      if (incoming.id !== previous.id) {
        detectionGeneration += 1;
        detecting = false;
        detectNotice = null;
        detectError = null;
        resetDocumentCheck();
        pickingFolder = false;
        const draft = readConfigDraft(incoming.id);
        form = draft ?? formFromProject(incoming);
        formVersion += 1;
        void loadBranches(incoming.id);
      } else if (!wasDirty) {
        form = formFromProject(incoming);
        formVersion += 1;
        resetDocumentCheck();
      }
    });
  });

  $effect(() => {
    const shouldDetect = detectOnOpen;
    untrack(() => {
      if (!shouldDetect) {
        autoDetectConsumed = false;
        return;
      }
      if (autoDetectConsumed) return;
      autoDetectConsumed = true;
      void detectCommands();
      onDetectOnOpenConsumed?.();
    });
  });

  $effect(() => {
    const signature = formSignature(form);
    const dirtyNow = signature !== savedSignature;
    const projectId = project.id;
    if (dirtyNow) {
      setProjectDraft(
        projectId,
        CONFIG_DRAFT_FIELD,
        JSON.stringify($state.snapshot(form)),
      );
    } else {
      clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
    }
    untrack(() => onConfigDirtyChange?.(dirtyNow));
  });

  function errorId(key: string): string {
    return `settings-error-${key.replace(/[^a-zA-Z0-9_-]/g, '-')}`;
  }

  function errorFor(key: string): string | undefined {
    return fieldErrors[key];
  }

  function describedBy(key: string): string | undefined {
    return errorFor(key) ? errorId(key) : undefined;
  }

  function clearFieldError(key: string) {
    if (!(key in fieldErrors)) return;
    const next = { ...fieldErrors };
    delete next[key];
    fieldErrors = next;
  }

  function fieldElementId(key: string): string | null {
    if (key === 'name') return 'settings-name';
    if (key === 'baseBranch') return 'settings-base-branch';
    if (key === 'checkTimeoutSecs') return 'settings-timeout';
    if (key.startsWith('setup.')) {
      return `settings-setup-${key.slice('setup.'.length)}`;
    }
    if (key.startsWith('checks.')) {
      const rest = key.slice('checks.'.length);
      const [index, property] = rest.split('.');
      if (
        property === 'name' ||
        property === 'command' ||
        property === 'fix'
      ) {
        return `settings-check-${index}-${property}`;
      }
      return null;
    }
    if (key.startsWith('documents.')) {
      return `settings-document-${key.slice('documents.'.length)}`;
    }
    if (key.startsWith('documentExclusions.')) {
      return `settings-exclusion-${key.slice('documentExclusions.'.length)}`;
    }
    if (key.startsWith('models.')) {
      const role = key.slice('models.'.length);
      if (
        role === 'drafter' ||
        role === 'reviewer' ||
        role === 'implementer' ||
        role === 'escalation'
      ) {
        return `settings-model-${role}`;
      }
      return null;
    }
    if (key === 'tokenLimit') return 'settings-token-limit';
    return null;
  }

  function orderedFieldKeys(): string[] {
    const keys = ['name', 'baseBranch'];
    form.setup.forEach((_, index) => keys.push(`setup.${index}`));
    form.checks.forEach((_, index) => {
      keys.push(`checks.${index}.name`);
      keys.push(`checks.${index}.command`);
      keys.push(`checks.${index}.fix`);
    });
    keys.push('checkTimeoutSecs');
    form.documents.forEach((_, index) => keys.push(`documents.${index}`));
    form.documentExclusions.forEach((_, index) =>
      keys.push(`documentExclusions.${index}`),
    );
    for (const role of MODEL_ROLES) keys.push(`models.${role.key}`);
    keys.push('models.escalation', 'tokenLimit');
    return keys;
  }

  async function focusFirstError(errors: Record<string, string>) {
    const first =
      orderedFieldKeys().find((key) => key in errors) ??
      Object.keys(errors)[0];
    if (!first) return;
    const elementId = fieldElementId(first);
    if (!elementId) return;
    await tick();
    document.getElementById(elementId)?.focus();
  }

  function addSetup() {
    fieldErrors = {};
    form.setup = [...form.setup, ''];
  }

  function removeSetup(index: number) {
    fieldErrors = {};
    form.setup = form.setup.filter((_, position) => position !== index);
  }

  function addCheck() {
    fieldErrors = {};
    form.checks = [...form.checks, { name: '', command: '', fix: '' }];
  }

  function removeCheck(index: number) {
    fieldErrors = {};
    form.checks = form.checks.filter((_, position) => position !== index);
  }

  function updateCheckFix(index: number, value: string) {
    clearFieldError(`checks.${index}.fix`);
    form.checks[index].fix = value;
  }

  async function useSuggestedFix(index: number, fix: string) {
    updateCheckFix(index, fix);
    await tick();
    document.getElementById(`settings-check-${index}-fix`)?.focus();
  }

  function updateModel(
    key: 'drafter' | 'reviewer' | 'implementer',
    choice: ModelChoice,
  ) {
    const effort = normalizeEffort(choice.effort);
    form.models[key] =
      effort === null
        ? { cli: choice.cli, model: choice.model }
        : { cli: choice.cli, model: choice.model, effort };
  }

  function discardChanges() {
    form = formFromProject(project);
    formVersion += 1;
    fieldErrors = {};
    formError = null;
    savedNotice = false;
    detectNotice = null;
    detectError = null;
    resetDocumentCheck();
    pickingFolder = false;
  }

  async function save() {
    if (saving) return;
    saving = true;
    formError = null;
    savedNotice = false;
    fieldErrors = {};
    const payload: Project = {
      id: project.id,
      name: form.name,
      config: {
        repo: project.config.repo,
        baseBranch: form.baseBranch,
        setup: [...form.setup],
        checks: cloneChecks(form.checks),
        checkTimeoutSecs: secondsFromMinutes(form.timeoutMinutes),
        documents: [...form.documents],
        documentExclusions: [...form.documentExclusions],
        tokenLimit: formTokenLimit(form),
      },
      models: cloneModels(form.models),
    };
    try {
      const updated = await updateProject(payload);
      if (payload.id !== project.id) {
        clearProjectDraft(payload.id, CONFIG_DRAFT_FIELD);
        onSaved?.(updated);
        return;
      }
      savedSignature = projectSignature(updated);
      form = formFromProject(updated);
      formVersion += 1;
      knownProject = updated;
      clearProjectDraft(project.id, CONFIG_DRAFT_FIELD);
      detectNotice = null;
      resetDocumentCheck();
      savedNotice = true;
      if (scrollElement) scrollElement.scrollTop = 0;
      onSaved?.(updated);
    } catch (error) {
      if (payload.id !== project.id) return;
      const appError = toAppError(error);
      formError = appError.message;
      fieldErrors = appError.fields ?? {};
      // Los campos de modelo se desactivan al guardar y no admiten el foco.
      saving = false;
      await focusFirstError(fieldErrors);
    } finally {
      saving = false;
    }
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    await save();
  }

  function openRemoveDialog() {
    removeError = null;
    confirmingRemove = true;
  }

  function closeRemoveDialog() {
    confirmingRemove = false;
  }

  async function confirmRemove() {
    if (removing) return;
    removing = true;
    removeError = null;
    try {
      await removeProject(project.id);
      clearProjectDrafts(project.id);
      closeRemoveDialog();
      onRemoved?.(project.id);
    } catch (error) {
      removeError = toAppError(error).message;
    } finally {
      removing = false;
    }
  }
</script>

<section class="project-settings" aria-label="Configuración del proyecto">
  <div class="settings-scroll" bind:this={scrollElement}>
    <header class="settings-head">
      {#if onBack}
        <button type="button" class="back-button" onclick={onBack}>
          Volver a {project.name}
        </button>
      {/if}
      <h1 id="settings-title" tabindex="-1">Configuración</h1>
    </header>

    {#if saving}
      <p class="notice" role="status">Guardando configuración…</p>
    {/if}
    {#if savedNotice && !dirty}
      <p class="notice" role="status">Cambios guardados.</p>
    {/if}
    {#if formError}
      <p class="notice error" role="alert">{formError}</p>
    {/if}

    <form
      id="project-settings-form"
      class="settings-form"
      onsubmit={handleSubmit}
      novalidate
    >
      <section class="settings-section" aria-labelledby="settings-project-title">
        <h2 id="settings-project-title">Proyecto</h2>

        <div class="field">
          <label for="settings-name">Nombre</label>
          <input
            id="settings-name"
            type="text"
            bind:value={form.name}
            aria-invalid={errorFor('name') ? 'true' : undefined}
            aria-describedby={describedBy('name')}
          />
          {#if errorFor('name')}
            <p id={errorId('name')} class="field-error">{errorFor('name')}</p>
          {/if}
        </div>

        <div class="field">
          <label for="settings-repo">Repositorio</label>
          <input
            id="settings-repo"
            type="text"
            readonly
            value={project.config.repo}
          />
          <p class="hint">El repositorio no se puede cambiar.</p>
        </div>

        <div class="field">
          <label for="settings-base-branch">Rama de partida</label>
          <select
            id="settings-base-branch"
            bind:value={form.baseBranch}
            aria-invalid={errorFor('baseBranch') ? 'true' : undefined}
            aria-describedby={describedBy('baseBranch')}
          >
            {#if branchOptions.length === 0}
              <option value={form.baseBranch}>
                {form.baseBranch || 'Sin ramas'}
              </option>
            {/if}
            {#each branchOptions as branch (branch)}
              <option value={branch}>{branch}</option>
            {/each}
          </select>
          {#if branchesLoading}
            <p class="hint" role="status">Cargando ramas…</p>
          {:else if branchesError}
            <p class="notice error" role="alert">{branchesError}</p>
          {:else if savedBranchMissing}
            <p class="hint">
              La rama guardada ya no está en el repositorio.
            </p>
          {/if}
          {#if errorFor('baseBranch')}
            <p id={errorId('baseBranch')} class="field-error">
              {errorFor('baseBranch')}
            </p>
          {/if}
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-prep-title">
        <h2 id="settings-prep-title">Preparación</h2>
        <fieldset class="group">
          <legend class="visually-hidden">Comandos de preparación</legend>
          {#if form.setup.length === 0}
            <p class="hint">No hay comandos de preparación.</p>
          {/if}
          {#each form.setup as _, index (index)}
            {@const key = `setup.${index}`}
            <div class="row">
              <div class="field">
                <label class="visually-hidden" for={`settings-setup-${index}`}>
                  Comando de preparación {index + 1}
                </label>
                <input
                  id={`settings-setup-${index}`}
                  type="text"
                  bind:value={form.setup[index]}
                  aria-invalid={errorFor(key) ? 'true' : undefined}
                  aria-describedby={describedBy(key)}
                />
                {#if errorFor(key)}
                  <p id={errorId(key)} class="field-error">{errorFor(key)}</p>
                {/if}
              </div>
              <button
                type="button"
                onclick={() => removeSetup(index)}
                aria-label={`Quitar comando de preparación ${index + 1}`}
              >
                Quitar
              </button>
            </div>
          {/each}
          <button type="button" onclick={addSetup}>
            Añadir comando de preparación
          </button>
        </fieldset>

        <div class="detect-commands">
          <button
            type="button"
            onclick={() => void detectCommands()}
            disabled={detecting}
          >
            {detecting ? 'Detectando…' : 'Detectar comandos'}
          </button>
          {#if detectError}
            <p class="notice error" role="alert">{detectError}</p>
          {/if}
          {#if detectNotice === 'detected'}
            <p class="notice" role="status">
              Comandos detectados en el repositorio. Revísalos y guarda.
            </p>
          {:else if detectNotice === 'empty'}
            <p class="notice" role="status">
              No se han reconocido comandos. Añádelos para que los cambios se
              verifiquen.
            </p>
          {:else if detectNotice === 'none'}
            <p class="notice" role="status">No hay comandos nuevos.</p>
          {/if}
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-checks-title">
        <h2 id="settings-checks-title">Comprobaciones</h2>
        <div class="notice warning">
          <p>
            Las comprobaciones ejecutan código escrito por agentes con tus
            permisos.
          </p>
        </div>
        {#if form.checks.length === 0}
          <p class="notice warning" role="status">
            Este proyecto no tiene comprobaciones: los cambios no se verificarán.
          </p>
        {/if}
        <fieldset class="group">
          <legend class="visually-hidden">Comprobaciones</legend>
          {#if form.checks.length > 0}
            <div class="check-row column-names" aria-hidden="true">
              <span>Nombre</span>
              <span>Comando</span>
            </div>
          {/if}
          {#each form.checks as _, index (index)}
            {@const nameKey = `checks.${index}.name`}
            {@const commandKey = `checks.${index}.command`}
            {@const fixKey = `checks.${index}.fix`}
            {@const fixValue = form.checks[index].fix ?? ''}
            {@const suggestedFix = knownFix(form.checks[index].command)}
            <div class="check-item">
              <div class="check-row">
                <div class="field">
                  <label
                    class="visually-hidden"
                    for={`settings-check-${index}-name`}
                  >
                    Nombre de la comprobación {index + 1}
                  </label>
                  <input
                    id={`settings-check-${index}-name`}
                    type="text"
                    bind:value={form.checks[index].name}
                    oninput={() => clearFieldError(nameKey)}
                    aria-invalid={errorFor(nameKey) ? 'true' : undefined}
                    aria-describedby={describedBy(nameKey)}
                  />
                  {#if errorFor(nameKey)}
                    <p id={errorId(nameKey)} class="field-error">
                      {errorFor(nameKey)}
                    </p>
                  {/if}
                </div>
                <div class="field">
                  <label
                    class="visually-hidden"
                    for={`settings-check-${index}-command`}
                  >
                    Comando de la comprobación {index + 1}
                  </label>
                  <input
                    id={`settings-check-${index}-command`}
                    type="text"
                    bind:value={form.checks[index].command}
                    oninput={() => clearFieldError(commandKey)}
                    aria-invalid={errorFor(commandKey) ? 'true' : undefined}
                    aria-describedby={describedBy(commandKey)}
                  />
                  {#if errorFor(commandKey)}
                    <p id={errorId(commandKey)} class="field-error">
                      {errorFor(commandKey)}
                    </p>
                  {/if}
                </div>
                <button
                  type="button"
                  onclick={() => removeCheck(index)}
                  aria-label={`Quitar comprobación ${index + 1}`}
                >
                  Quitar
                </button>
              </div>
              <div class="field check-fix">
                <label for={`settings-check-${index}-fix`}>
                  Orden para arreglarla (opcional)
                </label>
                <div class="fix-line">
                  <input
                    id={`settings-check-${index}-fix`}
                    type="text"
                    value={fixValue}
                    oninput={(event) =>
                      updateCheckFix(index, event.currentTarget.value)}
                    aria-invalid={errorFor(fixKey) ? 'true' : undefined}
                    aria-describedby={describedBy(fixKey)}
                  />
                  {#if fixValue.trim() === '' && suggestedFix !== null}
                    <button
                      type="button"
                      onclick={() =>
                        void useSuggestedFix(index, suggestedFix)}
                    >
                      Usar «{suggestedFix}»
                    </button>
                  {/if}
                </div>
                {#if errorFor(fixKey)}
                  <p id={errorId(fixKey)} class="field-error">
                    {errorFor(fixKey)}
                  </p>
                {/if}
              </div>
            </div>
          {/each}
          <button type="button" onclick={addCheck}>Añadir comprobación</button>
        </fieldset>

        <div class="field narrow">
          <label for="settings-timeout">
            Límite de cada comprobación (minutos)
          </label>
          <input
            id="settings-timeout"
            type="number"
            min="0"
            step="any"
            value={form.timeoutMinutes}
            oninput={(event) => {
              form.timeoutMinutes = event.currentTarget.value;
            }}
            aria-invalid={errorFor('checkTimeoutSecs') ? 'true' : undefined}
            aria-describedby={describedBy('checkTimeoutSecs')}
          />
          {#if errorFor('checkTimeoutSecs')}
            <p id={errorId('checkTimeoutSecs')} class="field-error">
              {errorFor('checkTimeoutSecs')}
            </p>
          {/if}
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-documents-title">
        <h2 id="settings-documents-title">Documentos</h2>
        <p class="hint">
          La app busca aquí antes de redactar. Los originales no se modifican.
          Los títulos y los fragmentos relacionados se envían al proveedor del
          modelo que redacta. Los datos que use la propuesta quedan en el
          repositorio y los reciben también los modelos que revisan e
          implementan.
        </p>

        <fieldset class="group">
          <legend class="visually-hidden">Carpetas de documentos</legend>
          {#each form.documents as folder, index (index)}
            {@const key = `documents.${index}`}
            <div class="row">
              <div class="field">
                <label
                  class="visually-hidden"
                  for={`settings-document-${index}`}
                >
                  Carpeta de documentos {index + 1}
                </label>
                <input
                  id={`settings-document-${index}`}
                  type="text"
                  readonly
                  value={folder}
                  aria-invalid={errorFor(key) ? 'true' : undefined}
                  aria-describedby={describedBy(key)}
                />
                {#if errorFor(key)}
                  <p id={errorId(key)} class="field-error">{errorFor(key)}</p>
                {/if}
              </div>
              <button
                type="button"
                onclick={() => removeDocument(index)}
                aria-label={`Quitar carpeta ${index + 1}`}
              >
                Quitar
              </button>
            </div>
          {/each}
          <button
            type="button"
            onclick={() => void pickDocumentFolder()}
            disabled={pickingFolder}
          >
            Añadir carpeta
          </button>
        </fieldset>

        <fieldset class="group">
          <legend>No leer</legend>
          {#each form.documentExclusions as _, index (index)}
            {@const key = `documentExclusions.${index}`}
            <div class="row">
              <div class="field">
                <label
                  class="visually-hidden"
                  for={`settings-exclusion-${index}`}
                >
                  Exclusión {index + 1}
                </label>
                <input
                  id={`settings-exclusion-${index}`}
                  type="text"
                  value={form.documentExclusions[index]}
                  oninput={(event) => {
                    updateExclusion(index, event.currentTarget.value);
                  }}
                  aria-invalid={errorFor(key) ? 'true' : undefined}
                  aria-describedby={describedBy(key)}
                />
                {#if errorFor(key)}
                  <p id={errorId(key)} class="field-error">{errorFor(key)}</p>
                {/if}
              </div>
              <button
                type="button"
                onclick={() => removeExclusion(index)}
                aria-label={`Quitar exclusión ${index + 1}`}
              >
                Quitar
              </button>
            </div>
          {/each}
          <button type="button" onclick={addExclusion}>Añadir exclusión</button>
          <p class="hint">
            Solo afecta a esta búsqueda: si la carpeta está en el repositorio,
            los agentes pueden leerla como el resto del código. Los cambios se
            aplican a las ejecuciones nuevas.
          </p>
        </fieldset>

        {#if documentsError}
          <p class="notice error" role="alert">{documentsError}</p>
        {/if}
        {#if form.documents.length > 0}
          <div class="detect-commands">
            <button
              type="button"
              onclick={() => void checkProjectDocuments()}
              disabled={checkingDocuments}
            >
              {checkingDocuments ? 'Comprobando…' : 'Comprobar documentos'}
            </button>
            {#if documentsReport}
              <div class="notice documents-report" role="status">
                <p>
                  {documentsReport.files === 1
                    ? '1 documento legible.'
                    : `${documentsReport.files} documentos legibles.`}
                </p>
                {#if documentsReport.unreadable.length > 0}
                  <ul>
                    {#each documentsReport.unreadable as item, index (index)}
                      <li>
                        {item.path} ({unreadableReasonText(item.reason)})
                      </li>
                    {/each}
                  </ul>
                {/if}
                {#if documentsReport.unmatchedExclusions.length > 0}
                  <ul>
                    {#each documentsReport.unmatchedExclusions as exclusion, index (index)}
                      <li>
                        “{exclusion}” no coincide con nada en estas carpetas.
                      </li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {/if}
          </div>
        {/if}
      </section>

      <section class="settings-section" aria-labelledby="settings-models-title">
        <h2 id="settings-models-title">Modelos</h2>
        <div class="notice warning">
          <p>
            El código del proyecto se envía a los proveedores de los modelos
            elegidos.
          </p>
        </div>
        <fieldset class="group">
          <legend class="visually-hidden">Modelos por función</legend>
          {#each MODEL_ROLES as role (role.key)}
            {@const key = `models.${role.key}`}
            <div class="model-row">
              <fieldset class="model-group">
                <legend>{role.label}</legend>
                {#key formVersion}
                  <ModelFields
                    role={role.role}
                    choice={form.models[role.key]}
                    error={errorFor(key)}
                    errorId={errorId(key)}
                    cliId={`settings-cli-${role.key}`}
                    modelId={`settings-model-${role.key}`}
                    effortId={`settings-effort-${role.key}`}
                    hideLabels
                    disabled={saving}
                    onChange={(choice) => updateModel(role.key, choice)}
                  />
                {/key}
              </fieldset>
            </div>
          {/each}
          {#key formVersion}
            <EscalationFields
              choice={form.models.escalation}
              implementerCli={form.models.implementer.cli}
              idPrefix="settings"
              error={errorFor('models.escalation')}
              errorId={errorId('models.escalation')}
              hideLabels
              disabled={saving}
              onChange={(choice) => {
                form.models.escalation = choice;
              }}
            />
          {/key}
        </fieldset>
      </section>

      <section class="settings-section" aria-labelledby="settings-tokens-title">
        <h2 id="settings-tokens-title">Límite de tokens</h2>
        <label class="check-label">
          <input type="checkbox" bind:checked={form.tokenLimitEnabled} />
          <span>Parar al llegar a un número de tokens</span>
        </label>
        {#if form.tokenLimitEnabled}
          <div class="field narrow">
            <label for="settings-token-limit">Tokens por ejecución</label>
            <input
              id="settings-token-limit"
              type="number"
              min="10000"
              max="1000000000"
              step="1"
              value={form.tokenLimit}
              oninput={(event) => {
                form.tokenLimit = event.currentTarget.value;
              }}
              aria-invalid={errorFor('tokenLimit') ? 'true' : undefined}
              aria-describedby={errorFor('tokenLimit')
                ? `settings-token-hint ${errorId('tokenLimit')}`
                : 'settings-token-hint'}
            />
            {#if errorFor('tokenLimit')}
              <p id={errorId('tokenLimit')} class="field-error">
                {errorFor('tokenLimit')}
              </p>
            {/if}
          </div>
          <p id="settings-token-hint" class="hint">
            Cuenta la entrada y la salida de todos los agentes de una ejecución.
            Se comprueba entre tareas, así que puede pasarse un poco. Se aplica a
            las ejecuciones nuevas y a las que se reintenten desde la
            preparación.
          </p>
        {/if}
      </section>
    </form>

    <section class="settings-section danger-zone" aria-labelledby="remove-project-title">
      <h2 id="remove-project-title">Quitar proyecto</h2>
      <p class="hint">
        Deja de aparecer en la lista. No se borra tu repositorio ni las
        ejecuciones guardadas.
      </p>
      <button
        type="button"
        onclick={openRemoveDialog}
        disabled={removing}
      >
        Quitar proyecto
      </button>
    </section>
  </div>

  {#if dirty}
    <DecisionBar title="Hay cambios sin guardar" tone="idle">
      {#snippet actions()}
        <button
          type="button"
          onclick={discardChanges}
          disabled={saving}
        >
          Descartar cambios
        </button>
        <button
          type="button"
          class="primary"
          onclick={() => void save()}
          disabled={saving}
        >
          {saving ? 'Guardando…' : 'Guardar'}
        </button>
      {/snippet}
    </DecisionBar>
  {/if}

  <ConfirmDialog
    open={confirmingRemove}
    title="¿Quitar el proyecto?"
    confirmLabel="Quitar"
    danger
    busy={removing}
    error={removeError}
    onConfirm={() => void confirmRemove()}
    onCancel={closeRemoveDialog}
  >
    <p>
      El proyecto dejará de aparecer en la lista. No se borra tu repositorio ni
      las ejecuciones guardadas.
    </p>
  </ConfirmDialog>
</section>

<style>
  .project-settings {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .settings-scroll {
    /* Base 0: si no, el contenido largo encoge la barra de guardar. */
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
  }

  .settings-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    margin-bottom: 14px;
  }

  .settings-head h1 {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .settings-head h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .back-button {
    flex: none;
    max-width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .settings-form,
  .danger-zone {
    max-width: 720px;
  }

  .settings-form {
    display: flex;
    flex-direction: column;
    gap: 22px;
    min-width: 0;
  }

  .settings-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .settings-section > h2 {
    margin: 0;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--linea);
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
  }

  .settings-section .notice {
    margin: 0;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .group > :global(button) {
    align-self: flex-start;
  }

  .group > legend {
    margin-bottom: 2px;
    padding: 0;
    font-weight: 600;
  }

  .row,
  .check-row {
    display: grid;
    align-items: start;
    gap: 10px;
    min-width: 0;
  }

  .row {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .check-row {
    grid-template-columns: minmax(0, 1fr) minmax(0, 2.4fr) 76px;
  }

  .row > button,
  .check-row > button {
    min-height: 38px;
  }

  .check-item {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .check-item + .check-item {
    margin-top: 10px;
    border-top: 1px solid var(--linea);
    padding-top: 18px;
  }

  .fix-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .fix-line input {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .fix-line button {
    flex: none;
    max-width: 100%;
    min-height: 38px;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .column-names {
    margin-bottom: -6px;
    color: var(--tenue);
    font-size: 13px;
  }

  .model-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .model-group {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  .model-group > legend {
    padding: 0;
    margin-bottom: 4px;
    font-weight: 600;
  }

  .check-label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .check-label input {
    flex: none;
    width: auto;
  }

  .narrow {
    max-width: 22rem;
  }

  .detect-commands {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
  }

  .detect-commands .notice {
    margin: 0;
  }

  .documents-report ul {
    margin: 0.35rem 0 0;
    padding-left: 1.25rem;
  }

  .documents-report > :last-child {
    margin-bottom: 0;
  }

  .danger-zone {
    align-items: flex-start;
    margin-top: 32px;
  }

  .danger-zone > h2 {
    align-self: stretch;
  }

  @media (max-width: 560px) {
    .settings-scroll {
      padding: 16px 14px 20px;
    }
  }
</style>
