<script module lang="ts">
  let nextHelpDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type {
    AgentKind,
    AgentOverride,
    ModelChoice,
    Models,
    Run,
  } from './api';
  import { copyModelChoice } from './agents';
  import DecisionBar from './DecisionBar.svelte';
  import ModelFields from './ModelFields.svelte';
  import EscalationFields from './EscalationFields.svelte';
  import { cloneModels } from './config';
  import { normalizeEffort, sameChoice } from './effort';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

  type AgentChoiceState = {
    id: string;
    name: string;
    kind: AgentKind;
    originalChoice: ModelChoice | null;
    choice: ModelChoice | null;
    mode: 'function' | 'other';
    excluded: boolean;
  };

  type Props = {
    run: Run;
    busy?: boolean;
    fieldErrors?: Record<string, string>;
    notices?: Snippet;
    noticeCount?: number;
    onRetry: (
      models: Models | null,
      agents: AgentOverride[] | null,
    ) => Promise<boolean> | boolean | void;
    onRevise?: (comment: string) => Promise<boolean> | boolean | void;
  };

  let {
    run,
    busy = false,
    fieldErrors = {},
    notices,
    noticeCount = 0,
    onRetry,
    onRevise,
  }: Props = $props();

  const REVISE_FIELD = 'comment:revise';
  const uid = `help-decision-${++nextHelpDecisionId}`;
  const MODEL_ROLES = [
    { key: 'drafter', role: 'redactar' },
    { key: 'reviewer', role: 'revisar' },
    { key: 'implementer', role: 'implementar' },
  ] as const satisfies ReadonlyArray<{
    key: 'drafter' | 'reviewer' | 'implementer';
    role: 'redactar' | 'revisar' | 'implementar';
  }>;

  type RoleKey = (typeof MODEL_ROLES)[number]['key'];

  function sameModels(a: Models, b: Models): boolean {
    return (
      MODEL_ROLES.every((role) => sameChoice(a[role.key], b[role.key])) &&
      sameChoice(a.escalation, b.escalation)
    );
  }

  function buildAgentStates(
    agents: Run['agents'],
  ): AgentChoiceState[] {
    return (agents ?? []).map((agent) => {
      const original = copyModelChoice(agent.choice);
      return {
        id: agent.id,
        name: agent.name,
        kind: agent.kind,
        originalChoice: original,
        choice: original ? copyModelChoice(original) : null,
        mode: original ? 'other' : 'function',
        excluded: false,
      };
    });
  }

  function defaultAgentChoice(kind: AgentKind, models: Models): ModelChoice {
    const base = kind === 'implementer' ? models.implementer : models.reviewer;
    return copyModelChoice(base) ?? { cli: base.cli, model: base.model };
  }

  let currentRunId = $state(untrack(() => run.id));
  let baseModels = $state<Models>(cloneModels(untrack(() => run.models)));
  let selected = $state<Models>(cloneModels(untrack(() => run.models)));
  let agentStates = $state<AgentChoiceState[]>(
    untrack(() => buildAgentStates(run.agents)),
  );
  let comment = $state(
    getRunDraft(untrack(() => run.id), REVISE_FIELD),
  );
  let formOpen = $state<'models' | 'revise' | null>(null);
  let sending = $state(false);
  let destroyed = false;
  let lastFieldErrorKey = '';

  onDestroy(() => {
    destroyed = true;
  });

  $effect(() => {
    const id = run.id;
    const incoming = run;
    untrack(() => {
      if (id !== currentRunId) {
        currentRunId = id;
        baseModels = cloneModels(incoming.models);
        selected = cloneModels(incoming.models);
        agentStates = buildAgentStates(incoming.agents);
        comment = getRunDraft(id, REVISE_FIELD);
        formOpen = null;
        sending = false;
        lastFieldErrorKey = '';
      }
    });
  });

  $effect(() => {
    const key = Object.keys(fieldErrors ?? {}).sort().join(',');
    untrack(() => {
      if (key === '') {
        lastFieldErrorKey = '';
        return;
      }
      if (key !== lastFieldErrorKey) {
        formOpen = 'models';
      }
      lastFieldErrorKey = key;
    });
  });

  const help = $derived(run.help);
  const tokenLimit = $derived(help?.tokenLimit === true);
  const canRevise = $derived(
    !tokenLimit && help?.resumePhase?.name === 'implementing',
  );
  const retryLabel = $derived(tokenLimit ? 'Seguir' : 'Reintentar');
  const disabled = $derived(busy || sending);
  const modelsDirty = $derived(!sameModels(selected, baseModels));
  const agentsDirty = $derived(
    agentStates.some(
      (state) =>
        state.excluded ||
        !sameChoice(
          state.mode === 'other' ? state.choice : null,
          state.originalChoice,
        ),
    ),
  );
  const dirty = $derived(modelsDirty || agentsDirty);

  function updateAgentMode(
    state: AgentChoiceState,
    mode: 'function' | 'other',
  ) {
    if (mode === state.mode) return;
    state.mode = mode;
    if (mode === 'other' && !state.choice) {
      state.choice = defaultAgentChoice(state.kind, selected);
    }
  }

  function updateAgentChoice(state: AgentChoiceState, choice: ModelChoice) {
    state.choice =
      copyModelChoice(choice) ?? { cli: choice.cli, model: choice.model };
  }

  function toggleAgentExcluded(state: AgentChoiceState, excluded: boolean) {
    state.excluded = excluded;
  }

  function agentError(id: string): string | undefined {
    return fieldErrors[`agents.${id}`];
  }

  function agentErrorId(index: number): string {
    return `${uid}-agent-error-${index}`;
  }

  function updateModel(role: RoleKey, choice: ModelChoice) {
    const effort = normalizeEffort(choice.effort);
    selected[role] =
      effort === null
        ? { cli: choice.cli, model: choice.model }
        : { cli: choice.cli, model: choice.model, effort };
  }

  function errorFor(role: RoleKey | 'escalation'): string | undefined {
    return fieldErrors[`models.${role}`];
  }

  function errorId(role: RoleKey | 'escalation'): string {
    return `${uid}-error-${role}`;
  }

  function updateComment(value: string) {
    comment = value;
    setRunDraft(run.id, REVISE_FIELD, value);
  }

  async function openModels() {
    if (disabled) return;
    formOpen = 'models';
    await tick();
    document.getElementById(`${uid}-cli-drafter`)?.focus();
  }

  async function closeModels() {
    if (sending) return;
    formOpen = null;
    await tick();
    document.getElementById(`${uid}-open-models`)?.focus();
  }

  async function openRevise() {
    if (disabled || !onRevise || !canRevise) return;
    formOpen = 'revise';
    await tick();
    document.getElementById(`${uid}-revise`)?.focus();
  }

  async function cancelRevise() {
    if (sending) return;
    formOpen = null;
    await tick();
    document.getElementById(`${uid}-open-revise`)?.focus();
  }

  async function retry() {
    if (disabled) return;
    const modelsPayload = sameModels(selected, baseModels)
      ? null
      : cloneModels(selected);
    const agentsPayload = agentsDirty
      ? agentStates
          .filter((state) => !state.excluded)
          .map((state) => ({
            id: state.id,
            choice:
              state.mode === 'other' ? copyModelChoice(state.choice) : null,
          }))
      : null;
    sending = true;
    try {
      await onRetry(modelsPayload, agentsPayload);
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed) sending = false;
    }
  }

  async function revise() {
    if (disabled || !onRevise) return;
    const sentRunId = run.id;
    const sentText = comment;
    sending = true;
    let ok = false;
    try {
      const result = await onRevise(sentText.trim());
      ok = result !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, REVISE_FIELD);
      if (!destroyed && run.id === sentRunId) {
        if (comment === sentText) comment = '';
        formOpen = null;
      }
    }
  }

  function handleReviseKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      void revise();
    }
  }
</script>

{#snippet formContent()}
  {#if formOpen === 'models'}
    {#key currentRunId}
      <fieldset class="decision-form models-form">
        <legend>Modelos por función</legend>
        {#each MODEL_ROLES as role (role.key)}
          {@const fieldError = errorFor(role.key)}
          <ModelFields
            role={role.role}
            choice={selected[role.key]}
            error={fieldError}
            errorId={errorId(role.key)}
            cliId={`${uid}-cli-${role.key}`}
            modelId={`${uid}-model-${role.key}`}
            effortId={`${uid}-effort-${role.key}`}
            disabled={disabled}
            onChange={(choice) => updateModel(role.key, choice)}
          />
        {/each}
        <EscalationFields
          choice={selected.escalation}
          implementerCli={selected.implementer.cli}
          idPrefix={uid}
          error={errorFor('escalation')}
          errorId={errorId('escalation')}
          disabled={disabled}
          onChange={(choice) => {
            selected.escalation = choice;
          }}
        />
        {#if agentStates.length > 0}
          <div class="agent-models">
            <h3>Agentes</h3>
            {#each agentStates as state, index (state.id)}
              {@const fieldError = agentError(state.id)}
              <fieldset
                class="agent-model"
                aria-describedby={fieldError ? agentErrorId(index) : undefined}
              >
                <legend>{state.name}</legend>
                <div class="agent-model-options">
                  <label class="radio-option">
                    <input
                      type="radio"
                      name={`${uid}-agent-${index}-mode`}
                      value="function"
                      checked={state.mode === 'function'}
                      disabled={disabled || state.excluded}
                      aria-describedby={fieldError
                        ? agentErrorId(index)
                        : undefined}
                      onchange={() => updateAgentMode(state, 'function')}
                    />
                    <span>El de la función</span>
                  </label>
                  <label class="radio-option">
                    <input
                      type="radio"
                      name={`${uid}-agent-${index}-mode`}
                      value="other"
                      checked={state.mode === 'other'}
                      disabled={disabled || state.excluded}
                      aria-describedby={fieldError
                        ? agentErrorId(index)
                        : undefined}
                      onchange={() => updateAgentMode(state, 'other')}
                    />
                    <span>Otro</span>
                  </label>
                  <label class="check-label agent-exclude">
                    <input
                      type="checkbox"
                      checked={state.excluded}
                      disabled={disabled}
                      onchange={(event) =>
                        toggleAgentExcluded(
                          state,
                          event.currentTarget.checked,
                        )}
                    />
                    <span>Seguir sin este agente</span>
                  </label>
                </div>
                {#if !state.excluded && state.mode === 'other' && state.choice}
                  <ModelFields
                    role={state.kind === 'implementer'
                      ? 'implementar'
                      : 'revisar'}
                    choice={state.choice}
                    error={fieldError}
                    errorId={agentErrorId(index)}
                    cliId={`${uid}-agent-${index}-cli`}
                    modelId={`${uid}-agent-${index}-model`}
                    effortId={`${uid}-agent-${index}-effort`}
                    {disabled}
                    onChange={(choice) => updateAgentChoice(state, choice)}
                  />
                {:else if fieldError}
                  <p id={agentErrorId(index)} class="field-error">
                    {fieldError}
                  </p>
                {/if}
              </fieldset>
            {/each}
          </div>
        {/if}
      </fieldset>
    {/key}
  {:else if formOpen === 'revise'}
    <div class="decision-form field">
      <label for={`${uid}-revise`}>
        Comentario para corregir la propuesta (opcional)
      </label>
      <textarea
        id={`${uid}-revise`}
        bind:value={comment}
        oninput={(event) => updateComment(event.currentTarget.value)}
        onkeydown={handleReviseKeydown}
      ></textarea>
    </div>
  {/if}
{/snippet}

{#snippet actionsContent()}
  {#if formOpen === 'revise'}
    <button
      type="button"
      onclick={() => void cancelRevise()}
      disabled={disabled}
    >
      Cancelar
    </button>
    <button
      type="button"
      class="turn"
      onclick={() => void revise()}
      disabled={disabled}
    >
      Enviar
    </button>
  {:else if formOpen === 'models'}
    <button
      type="button"
      id={`${uid}-open-models`}
      onclick={() => void closeModels()}
      disabled={disabled}
    >
      Cerrar
    </button>
    <button
      type="button"
      class="turn"
      onclick={() => void retry()}
      disabled={disabled}
    >
      {retryLabel}
    </button>
  {:else}
    <button
      type="button"
      id={`${uid}-open-models`}
      onclick={() => void openModels()}
      disabled={disabled}
    >
      Cambiar modelos
    </button>
    {#if canRevise}
      <button
        type="button"
        id={`${uid}-open-revise`}
        onclick={() => void openRevise()}
        disabled={disabled}
      >
        Corregir la propuesta
      </button>
    {/if}
    <button
      type="button"
      class="turn"
      onclick={() => void retry()}
      disabled={disabled}
    >
      {retryLabel}
    </button>
  {/if}
{/snippet}

<DecisionBar
  title={formOpen === 'revise' ? 'Corregir la propuesta' : 'Necesita tu ayuda'}
  note={dirty ? 'Se usarán los modelos que has cambiado.' : undefined}
  tone="turn"
  {noticeCount}
  {notices}
  form={formOpen ? formContent : undefined}
  actions={actionsContent}
/>

<style>
  .decision-form {
    padding-bottom: 12px;
    min-width: 0;
  }

  .models-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0 0 12px;
    border: 0;
    min-width: 0;
  }

  .models-form > legend {
    padding: 0;
    margin-bottom: 2px;
    font-weight: 600;
  }

  .decision-form textarea {
    min-height: 4.5rem;
  }

  .agent-models {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding-top: 8px;
    border-top: 1px solid var(--linea);
  }

  .agent-models h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }

  .agent-model {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .agent-model > legend {
    padding: 0;
    margin-bottom: 2px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .agent-model-options {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    min-width: 0;
  }

  .radio-option,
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

  .radio-option input,
  .check-label input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }
</style>
