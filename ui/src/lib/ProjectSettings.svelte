<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    projectBranches,
    removeProject,
    toAppError,
    updateProject,
    type Check,
    type ExecCli,
    type ModelChoice,
    type Models,
    type Project,
  } from './api';
  import {
    clearProjectDraft,
    clearProjectDrafts,
    getProjectDraft,
    setProjectDraft,
  } from './drafts';

  type Props = {
    project: Project;
    onSaved?: (project: Project) => void;
    onRemoved?: (id: string) => void;
  };

  let { project, onSaved, onRemoved }: Props = $props();

  const CONFIG_DRAFT_FIELD = 'config';

  const MODEL_ROLES = [
    { key: 'drafter', label: 'Redactar' },
    { key: 'reviewer', label: 'Revisar' },
    { key: 'implementer', label: 'Implementar' },
  ] as const satisfies ReadonlyArray<{ key: keyof Models; label: string }>;

  type FormState = {
    name: string;
    baseBranch: string;
    setup: string[];
    checks: Check[];
    timeoutMinutes: string;
    models: Models;
  };

  function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
  }

  function cloneModels(models: Models): Models {
    return {
      drafter: { ...models.drafter },
      reviewer: { ...models.reviewer },
      implementer: { ...models.implementer },
    };
  }

  function cloneChecks(checks: Check[]): Check[] {
    return checks.map((check) => ({
      name: check.name,
      command: check.command,
    }));
  }

  function minutesFromSeconds(seconds: number): string {
    const minutes = seconds / 60;
    if (Number.isInteger(minutes)) return String(minutes);
    return String(Number(minutes.toFixed(6)));
  }

  function secondsFromMinutes(minutes: string): number {
    const value = Number(minutes);
    if (!Number.isFinite(value)) return 0;
    return Math.round(value * 60);
  }

  function formFromProject(source: Project): FormState {
    return {
      name: source.name,
      baseBranch: source.config.baseBranch,
      setup: [...source.config.setup],
      checks: cloneChecks(source.config.checks),
      timeoutMinutes: minutesFromSeconds(source.config.checkTimeoutSecs),
      models: cloneModels(source.models),
    };
  }

  function parseChoice(value: unknown): ModelChoice | null {
    if (!isRecord(value)) return null;
    if (value.cli !== 'claude' && value.cli !== 'opencode') return null;
    if (typeof value.model !== 'string') return null;
    return { cli: value.cli, model: value.model };
  }

  function parseForm(value: unknown): FormState | null {
    if (!isRecord(value)) return null;
    if (typeof value.name !== 'string') return null;
    if (typeof value.baseBranch !== 'string') return null;
    if (typeof value.timeoutMinutes !== 'string') return null;
    if (
      !Array.isArray(value.setup) ||
      !value.setup.every((item) => typeof item === 'string')
    ) {
      return null;
    }
    if (
      !Array.isArray(value.checks) ||
      !value.checks.every(
        (item) =>
          isRecord(item) &&
          typeof item.name === 'string' &&
          typeof item.command === 'string',
      )
    ) {
      return null;
    }
    if (!isRecord(value.models)) return null;
    const drafter = parseChoice(value.models.drafter);
    const reviewer = parseChoice(value.models.reviewer);
    const implementer = parseChoice(value.models.implementer);
    if (!drafter || !reviewer || !implementer) return null;
    return {
      name: value.name,
      baseBranch: value.baseBranch,
      setup: [...value.setup],
      checks: value.checks.map((item) => {
        const check = item as { name: string; command: string };
        return { name: check.name, command: check.command };
      }),
      timeoutMinutes: value.timeoutMinutes,
      models: { drafter, reviewer, implementer },
    };
  }

  function readConfigDraft(projectId: string): FormState | null {
    const raw = getProjectDraft(projectId, CONFIG_DRAFT_FIELD);
    if (!raw) return null;
    try {
      const parsed: unknown = JSON.parse(raw);
      const form = parseForm(parsed);
      if (!form) {
        clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
        return null;
      }
      return form;
    } catch {
      clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
      return null;
    }
  }

  function formSignature(form: FormState): string {
    return JSON.stringify({
      name: form.name,
      baseBranch: form.baseBranch,
      setup: form.setup,
      checks: form.checks.map((check) => ({
        name: check.name,
        command: check.command,
      })),
      checkTimeoutSecs: secondsFromMinutes(form.timeoutMinutes),
      models: {
        drafter: {
          cli: form.models.drafter.cli,
          model: form.models.drafter.model,
        },
        reviewer: {
          cli: form.models.reviewer.cli,
          model: form.models.reviewer.model,
        },
        implementer: {
          cli: form.models.implementer.cli,
          model: form.models.implementer.model,
        },
      },
    });
  }

  function projectSignature(source: Project): string {
    return JSON.stringify({
      name: source.name,
      baseBranch: source.config.baseBranch,
      setup: source.config.setup,
      checks: source.config.checks.map((check) => ({
        name: check.name,
        command: check.command,
      })),
      checkTimeoutSecs: source.config.checkTimeoutSecs,
      models: {
        drafter: {
          cli: source.models.drafter.cli,
          model: source.models.drafter.model,
        },
        reviewer: {
          cli: source.models.reviewer.cli,
          model: source.models.reviewer.model,
        },
        implementer: {
          cli: source.models.implementer.cli,
          model: source.models.implementer.model,
        },
      },
    });
  }

  const initialProject = untrack(() => project);
  const initialDraft = readConfigDraft(initialProject.id);
  let form = $state<FormState>(initialDraft ?? formFromProject(initialProject));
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

  let confirmingRemove = $state(false);
  let removeDialog = $state<HTMLDialogElement | undefined>(undefined);
  let removeError = $state<string | null>(null);
  let removing = $state(false);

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

  onMount(() => {
    destroyed = false;
    void loadBranches(project.id);
  });

  onDestroy(() => {
    destroyed = true;
    branchesGeneration += 1;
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
        const draft = readConfigDraft(incoming.id);
        form = draft ?? formFromProject(incoming);
        void loadBranches(incoming.id);
      } else if (!wasDirty) {
        form = formFromProject(incoming);
      }
    });
  });

  $effect(() => {
    const signature = formSignature(form);
    const projectId = project.id;
    if (signature !== savedSignature) {
      setProjectDraft(
        projectId,
        CONFIG_DRAFT_FIELD,
        JSON.stringify($state.snapshot(form)),
      );
    } else {
      clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
    }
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
      if (property === 'name' || property === 'command') {
        return `settings-check-${index}-${property}`;
      }
      return null;
    }
    if (key.startsWith('models.')) {
      const role = key.slice('models.'.length);
      if (role === 'drafter' || role === 'reviewer' || role === 'implementer') {
        return `settings-model-${role}`;
      }
      return null;
    }
    return null;
  }

  function orderedFieldKeys(): string[] {
    const keys = ['name', 'baseBranch'];
    form.setup.forEach((_, index) => keys.push(`setup.${index}`));
    form.checks.forEach((_, index) => {
      keys.push(`checks.${index}.name`);
      keys.push(`checks.${index}.command`);
    });
    keys.push('checkTimeoutSecs');
    for (const role of MODEL_ROLES) keys.push(`models.${role.key}`);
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
    form.checks = [...form.checks, { name: '', command: '' }];
  }

  function removeCheck(index: number) {
    fieldErrors = {};
    form.checks = form.checks.filter((_, position) => position !== index);
  }

  function updateModelCli(key: keyof Models, value: string) {
    form.models[key].cli = value as ExecCli;
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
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
      knownProject = updated;
      clearProjectDraft(project.id, CONFIG_DRAFT_FIELD);
      savedNotice = true;
      onSaved?.(updated);
    } catch (error) {
      if (payload.id !== project.id) return;
      const appError = toAppError(error);
      formError = appError.message;
      fieldErrors = appError.fields ?? {};
      await focusFirstError(fieldErrors);
    } finally {
      saving = false;
    }
  }

  async function openRemoveDialog() {
    removeError = null;
    confirmingRemove = true;
    await tick();
    if (removeDialog && !removeDialog.open) {
      removeDialog.showModal();
    }
  }

  function closeRemoveDialog() {
    removeDialog?.close();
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
  {#if saving}
    <p class="notice" role="status">Guardando configuración…</p>
  {/if}
  {#if savedNotice && !dirty}
    <p class="notice" role="status">Cambios guardados.</p>
  {/if}
  {#if formError}
    <p class="notice error" role="alert">{formError}</p>
  {/if}
  {#if dirty}
    <p class="notice warning" role="status">Tienes cambios sin guardar.</p>
  {/if}

  <form class="settings-form" onsubmit={handleSubmit} novalidate>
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

    <fieldset class="group">
      <legend>Comandos de preparación</legend>
      {#if form.setup.length === 0}
        <p class="hint">No hay comandos de preparación.</p>
      {/if}
      {#each form.setup as _, index (index)}
        {@const key = `setup.${index}`}
        <div class="row">
          <div class="field grow">
            <label for={`settings-setup-${index}`}>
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
            class="danger"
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

    <fieldset class="group">
      <legend>Comprobaciones</legend>
      <div class="notice warning">
        <p>
          Las comprobaciones ejecutan código escrito por agentes con tus
          permisos.
        </p>
        <p>
          El código del proyecto se envía a los proveedores de los modelos
          elegidos.
        </p>
      </div>
      {#if form.checks.length === 0}
        <p class="notice warning" role="status">
          Este proyecto no tiene comprobaciones: los cambios no se verificarán.
        </p>
      {/if}
      {#each form.checks as _, index (index)}
        {@const nameKey = `checks.${index}.name`}
        {@const commandKey = `checks.${index}.command`}
        <div class="check-row">
          <div class="field">
            <label for={`settings-check-${index}-name`}>
              Nombre de la comprobación {index + 1}
            </label>
            <input
              id={`settings-check-${index}-name`}
              type="text"
              bind:value={form.checks[index].name}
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
            <label for={`settings-check-${index}-command`}>
              Comando de la comprobación {index + 1}
            </label>
            <input
              id={`settings-check-${index}-command`}
              type="text"
              bind:value={form.checks[index].command}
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
            class="danger"
            onclick={() => removeCheck(index)}
            aria-label={`Quitar comprobación ${index + 1}`}
          >
            Quitar
          </button>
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

    <fieldset class="group">
      <legend>Modelos por función</legend>
      {#each MODEL_ROLES as role (role.key)}
        {@const key = `models.${role.key}`}
        <div class="model-row">
          <fieldset class="model-group">
            <legend>{role.label}</legend>
            <div class="model-fields">
              <div class="field">
                <label for={`settings-cli-${role.key}`}>
                  CLI para {role.label.toLowerCase()}
                </label>
                <select
                  id={`settings-cli-${role.key}`}
                  value={form.models[role.key].cli}
                  onchange={(event) => {
                    updateModelCli(role.key, event.currentTarget.value);
                  }}
                >
                  <option value="claude">Claude</option>
                  <option value="opencode">OpenCode</option>
                </select>
              </div>
              <div class="field grow">
                <label for={`settings-model-${role.key}`}>
                  Modelo para {role.label.toLowerCase()}
                </label>
                <input
                  id={`settings-model-${role.key}`}
                  type="text"
                  value={form.models[role.key].model}
                  oninput={(event) => {
                    form.models[role.key].model = event.currentTarget.value;
                  }}
                  aria-invalid={errorFor(key) ? 'true' : undefined}
                  aria-describedby={describedBy(key)}
                />
              </div>
            </div>
          </fieldset>
          {#if errorFor(key)}
            <p id={errorId(key)} class="field-error">{errorFor(key)}</p>
          {/if}
        </div>
      {/each}
    </fieldset>

    <div class="form-actions">
      <button type="submit" class="primary" disabled={saving}>
        Guardar cambios
      </button>
    </div>
  </form>

  <section class="danger-zone" aria-labelledby="remove-project-title">
    <h3 id="remove-project-title">Quitar proyecto</h3>
    <p class="hint">
      Deja de aparecer en la lista. No se borra tu repositorio ni las
      ejecuciones guardadas.
    </p>
    <button
      type="button"
      class="danger"
      onclick={() => void openRemoveDialog()}
      disabled={removing}
    >
      Quitar proyecto
    </button>
  </section>

  {#if confirmingRemove}
    <dialog
      bind:this={removeDialog}
      class="confirm-dialog"
      aria-labelledby="confirm-remove-title"
      oncancel={(event) => {
        event.preventDefault();
        closeRemoveDialog();
      }}
    >
      <h2 id="confirm-remove-title">¿Quitar el proyecto?</h2>
      <p>
        El proyecto dejará de aparecer en la lista. No se borra tu repositorio
        ni las ejecuciones guardadas.
      </p>
      {#if removeError}
        <p class="notice error" role="alert">{removeError}</p>
      {/if}
      <div class="dialog-actions">
        <button type="button" onclick={closeRemoveDialog} disabled={removing}>
          Cancelar
        </button>
        <button
          type="button"
          class="danger"
          onclick={() => void confirmRemove()}
          disabled={removing}
        >
          Quitar
        </button>
      </div>
    </dialog>
  {/if}
</section>

<style>
  .project-settings {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  .settings-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    min-width: 0;
    margin: 0;
    padding: 0.9rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .group > legend {
    padding: 0 0.25rem;
    font-weight: 700;
  }

  .row,
  .check-row,
  .model-fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 0.75rem;
    min-width: 0;
  }

  .model-row {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }

  .model-group {
    margin: 0;
    padding: 0.5rem 0.75rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    min-width: 0;
  }

  .model-group > legend {
    padding: 0 0.25rem;
    font-weight: 600;
  }

  .grow {
    flex: 1 1 14rem;
  }

  .narrow {
    max-width: 22rem;
  }

  .form-actions {
    display: flex;
    gap: 0.75rem;
  }

  .danger-zone {
    padding: 1rem;
    border: 1px solid var(--error);
    border-radius: 8px;
    background: var(--surface);
  }

  .confirm-dialog {
    max-width: min(32rem, calc(100vw - 2rem));
    padding: 1.25rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    color: var(--text);
  }

  .confirm-dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  .dialog-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.75rem;
  }
</style>
