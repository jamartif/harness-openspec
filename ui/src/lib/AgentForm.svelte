<script module lang="ts">
  let nextAgentFormId = 0;
</script>

<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    saveAgent,
    toAppError,
    type AgentInput,
    type AgentKind,
    type ModelChoice,
    type Project,
    type ProjectAgent,
    type ReviewStage,
  } from './api';
  import {
    copyModelChoice,
    defaultAgentSkillIds,
    parseAgentPaths,
    type AgentFormPrefill,
  } from './agents';
  import ModelFields from './ModelFields.svelte';

  type Props = {
    project: Project;
    agent?: ProjectAgent | null;
    prefill?: AgentFormPrefill | null;
    onSaved: (agents: ProjectAgent[]) => void;
    onCancel: () => void;
  };

  let {
    project,
    agent = null,
    prefill = null,
    onSaved,
    onCancel,
  }: Props = $props();

  const uid = `agent-form-${++nextAgentFormId}`;
  const initialAgent = untrack(() => agent);
  const initialPrefill = untrack(() => prefill);
  const initialProject = untrack(() => project);
  const initialSkills = initialProject.skills ?? [];
  const initialKind: AgentKind = initialAgent?.kind ?? 'reviewer';
  const warnings = untrack(() => initialPrefill?.warnings ?? []);

  let name = $state(initialAgent?.name ?? initialPrefill?.name ?? '');
  let kind = $state<AgentKind>(initialKind);
  let stages = $state<ReviewStage[]>(
    initialAgent ? [...(initialAgent.stages ?? [])] : ['diff'],
  );
  let pathsText = $state((initialAgent?.paths ?? []).join('\n'));
  let instructions = $state(
    initialAgent?.instructions ?? initialPrefill?.instructions ?? '',
  );
  let modelMode = $state<'project' | 'other'>(
    initialAgent?.choice ? 'other' : 'project',
  );
  let choice = $state<ModelChoice | null>(
    copyModelChoice(initialAgent?.choice),
  );
  let selectedSkillIds = $state<string[]>(
    initialAgent
      ? [...(initialAgent.skills ?? [])]
      : defaultAgentSkillIds(initialSkills, initialKind),
  );
  let fieldErrors = $state<Record<string, string>>({});
  let formError = $state<string | null>(null);
  let saving = $state(false);
  let destroyed = false;
  let nameInput = $state<HTMLInputElement>();

  const activeSkills = $derived(project.skills ?? []);

  onMount(() => {
    destroyed = false;
    nameInput?.focus();
  });

  onDestroy(() => {
    destroyed = true;
  });

  function fieldId(field: string): string {
    return `${uid}-${field}`;
  }

  function errorFor(field: string): string | undefined {
    return fieldErrors[field];
  }

  function errorId(field: string): string {
    return `${uid}-error-${field}`;
  }

  function describedBy(...ids: Array<string | undefined | false>): string | undefined {
    const present = ids.filter(
      (id): id is string => typeof id === 'string' && id !== '',
    );
    return present.length > 0 ? present.join(' ') : undefined;
  }

  function roleChoiceFor(value: AgentKind): ModelChoice {
    const base =
      value === 'implementer'
        ? project.models.implementer
        : project.models.reviewer;
    return copyModelChoice(base) ?? { cli: base.cli, model: base.model };
  }

  function updateKind(next: AgentKind) {
    if (next === kind) return;
    kind = next;
    if (!initialAgent) {
      selectedSkillIds = defaultAgentSkillIds(activeSkills, next);
    }
    if (modelMode === 'other' && !choice) {
      choice = roleChoiceFor(next);
    }
  }

  function setModelMode(next: 'project' | 'other') {
    if (next === modelMode) return;
    modelMode = next;
    if (next === 'other' && !choice) {
      choice = roleChoiceFor(kind);
    }
  }

  function toggleStage(stage: ReviewStage, checked: boolean) {
    const next = checked
      ? [...stages, stage]
      : stages.filter((item) => item !== stage);
    stages = (['spec', 'diff'] as const).filter((item) =>
      next.includes(item),
    );
  }

  function toggleSkill(id: string, checked: boolean) {
    if (checked) {
      if (!selectedSkillIds.includes(id)) {
        selectedSkillIds = [...selectedSkillIds, id];
      }
    } else {
      selectedSkillIds = selectedSkillIds.filter((item) => item !== id);
    }
  }

  function updateChoice(next: ModelChoice) {
    choice =
      copyModelChoice(next) ?? { cli: next.cli, model: next.model };
  }

  async function focusFirstError() {
    await tick();
    if (destroyed) return;
    const order = ['name', 'stages', 'paths', 'choice', 'instructions'];
    for (const field of order) {
      if (!fieldErrors[field]) continue;
      if (field === 'name') {
        document.getElementById(fieldId('name'))?.focus();
        return;
      }
      if (field === 'instructions') {
        document.getElementById(fieldId('instructions'))?.focus();
        return;
      }
      if (field === 'paths') {
        document.getElementById(fieldId('paths'))?.focus();
        return;
      }
      if (field === 'stages') {
        document
          .getElementById(
            stages.includes('spec')
              ? fieldId('stage-spec')
              : fieldId('stage-diff'),
          )
          ?.focus();
        return;
      }
      if (field === 'choice') {
        document.getElementById(fieldId('model'))?.focus();
        return;
      }
    }
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    saving = true;
    formError = null;
    fieldErrors = {};
    const payload: AgentInput = {
      id: initialAgent?.id ?? null,
      name,
      instructions,
      kind,
      paths: kind === 'implementer' ? parseAgentPaths(pathsText) : [],
      stages: kind === 'reviewer' ? [...stages] : [],
      choice: modelMode === 'other' ? copyModelChoice(choice) : null,
      skills: [...selectedSkillIds],
    };
    try {
      const result = await saveAgent(project.id, payload);
      if (destroyed) return;
      onSaved(result);
    } catch (error) {
      if (destroyed) return;
      const appError = toAppError(error);
      formError = appError.message;
      fieldErrors = appError.fields ?? {};
      if (fieldErrors.choice && modelMode === 'project') {
        modelMode = 'other';
        if (!choice) choice = roleChoiceFor(kind);
      }
      if (fieldErrors.paths && kind !== 'implementer') {
        kind = 'implementer';
      }
      if (fieldErrors.stages && kind !== 'reviewer') {
        kind = 'reviewer';
      }
      saving = false;
      await focusFirstError();
    } finally {
      if (!destroyed) saving = false;
    }
  }
</script>

<section class="agent-form" aria-labelledby={`${uid}-title`}>
  <h3 id={`${uid}-title`}>
    {initialAgent ? 'Editar agente' : 'Crear agente'}
  </h3>
  {#if warnings.length > 0}
    <div class="agent-warnings">
      {#each warnings as warning, index (index)}
        <p class="notice warning" role="status">{warning}</p>
      {/each}
    </div>
  {/if}
  {#if formError}
    <p class="notice error" role="alert">{formError}</p>
  {/if}
  <form onsubmit={handleSubmit} novalidate>
    <div class="field">
      <label for={fieldId('name')}>Nombre</label>
      <input
        id={fieldId('name')}
        bind:this={nameInput}
        type="text"
        bind:value={name}
        disabled={saving}
        aria-invalid={errorFor('name') ? 'true' : undefined}
        aria-describedby={describedBy(errorFor('name') && errorId('name'))}
      />
      {#if errorFor('name')}
        <p id={errorId('name')} class="field-error">{errorFor('name')}</p>
      {/if}
    </div>

    <fieldset class="kind-options">
      <legend>Qué hace</legend>
      <label class="radio-label">
        <input
          type="radio"
          name={`${uid}-kind`}
          value="reviewer"
          checked={kind === 'reviewer'}
          disabled={saving}
          onchange={() => updateKind('reviewer')}
        />
        <span>Revisar</span>
      </label>
      <label class="radio-label">
        <input
          type="radio"
          name={`${uid}-kind`}
          value="implementer"
          checked={kind === 'implementer'}
          disabled={saving}
          onchange={() => updateKind('implementer')}
        />
        <span>Implementar</span>
      </label>
    </fieldset>

    {#if kind === 'reviewer'}
      <fieldset
        class="stage-options"
        aria-describedby={describedBy(
          errorFor('stages') && errorId('stages'),
        )}
      >
        <legend>Qué revisa</legend>
        <label class="check-label">
          <input
            id={fieldId('stage-spec')}
            type="checkbox"
            checked={stages.includes('spec')}
            disabled={saving}
            aria-invalid={errorFor('stages') ? 'true' : undefined}
            aria-describedby={describedBy(
              errorFor('stages') && errorId('stages'),
            )}
            onchange={(event) =>
              toggleStage('spec', event.currentTarget.checked)}
          />
          <span>La propuesta</span>
        </label>
        <label class="check-label">
          <input
            id={fieldId('stage-diff')}
            type="checkbox"
            checked={stages.includes('diff')}
            disabled={saving}
            aria-invalid={errorFor('stages') ? 'true' : undefined}
            aria-describedby={describedBy(
              errorFor('stages') && errorId('stages'),
            )}
            onchange={(event) =>
              toggleStage('diff', event.currentTarget.checked)}
          />
          <span>El resultado</span>
        </label>
        {#if errorFor('stages')}
          <p id={errorId('stages')} class="field-error">
            {errorFor('stages')}
          </p>
        {/if}
      </fieldset>
    {:else}
      <div class="field">
        <label for={fieldId('paths')}>Rutas</label>
        <textarea
          id={fieldId('paths')}
          rows="3"
          bind:value={pathsText}
          disabled={saving}
          aria-invalid={errorFor('paths') ? 'true' : undefined}
          aria-describedby={describedBy(
            errorFor('paths') && errorId('paths'),
            `${fieldId('paths-help')}`,
          )}
        ></textarea>
        <p id={`${fieldId('paths-help')}`} class="hint">
          Hará las tareas que toquen estas rutas, por ejemplo ui/ o *.svelte.
          Sin rutas, hará todas.
        </p>
        {#if errorFor('paths')}
          <p id={errorId('paths')} class="field-error">{errorFor('paths')}</p>
        {/if}
      </div>
    {/if}

    <fieldset class="model-mode">
      <legend>Modelo</legend>
      <label class="radio-label">
        <input
          type="radio"
          name={`${uid}-model-mode`}
          value="project"
          checked={modelMode === 'project'}
          disabled={saving}
          onchange={() => setModelMode('project')}
        />
        <span>El del proyecto</span>
      </label>
      <label class="radio-label">
        <input
          type="radio"
          name={`${uid}-model-mode`}
          value="other"
          checked={modelMode === 'other'}
          disabled={saving}
          onchange={() => setModelMode('other')}
        />
        <span>Otro</span>
      </label>
    </fieldset>

    {#if modelMode === 'other' && choice}
      <ModelFields
        role={kind === 'implementer' ? 'implementar' : 'revisar'}
        {choice}
        error={errorFor('choice')}
        errorId={errorId('choice')}
        cliId={fieldId('cli')}
        modelId={fieldId('model')}
        effortId={fieldId('effort')}
        disabled={saving}
        onChange={updateChoice}
      />
    {/if}

    {#if activeSkills.length > 0}
      <fieldset class="agent-skills">
        <legend>Skills</legend>
        {#each activeSkills as skill (skill.id)}
          <label class="check-label">
            <input
              type="checkbox"
              checked={selectedSkillIds.includes(skill.id)}
              disabled={saving}
              onchange={(event) =>
                toggleSkill(skill.id, event.currentTarget.checked)}
            />
            <span>{skill.name}</span>
          </label>
        {/each}
      </fieldset>
    {/if}

    <div class="field">
      <label for={fieldId('instructions')}>Instrucciones</label>
      <textarea
        id={fieldId('instructions')}
        rows="10"
        bind:value={instructions}
        disabled={saving}
        aria-invalid={errorFor('instructions') ? 'true' : undefined}
        aria-describedby={describedBy(
          errorFor('instructions') && errorId('instructions'),
        )}
      ></textarea>
      {#if errorFor('instructions')}
        <p id={errorId('instructions')} class="field-error">
          {errorFor('instructions')}
        </p>
      {/if}
    </div>

    <div class="form-actions">
      <button type="submit" class="primary" disabled={saving}>
        {saving ? 'Guardando…' : 'Guardar'}
      </button>
      <button type="button" onclick={onCancel} disabled={saving}>
        Cancelar
      </button>
    </div>
  </form>
</section>

<style>
  .agent-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    max-width: 72ch;
    margin: 12px 0 6px;
    padding: 12px 14px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--hoja);
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .field,
  fieldset {
    min-width: 0;
  }

  .kind-options,
  .stage-options,
  .model-mode,
  .agent-skills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .kind-options legend,
  .stage-options legend,
  .model-mode legend,
  .agent-skills legend {
    margin-bottom: 2px;
    padding: 0;
    font-weight: 600;
  }

  .stage-options {
    flex-direction: column;
    align-items: flex-start;
  }

  .radio-label,
  .check-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    font-size: 13px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .radio-label input,
  .check-label input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .agent-warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .agent-warnings .notice {
    margin: 0;
  }

  .form-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
