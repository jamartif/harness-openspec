<script module lang="ts">
  let nextHelpDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { ModelChoice, Models, Run } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import ModelFields from './ModelFields.svelte';
  import EscalationFields from './EscalationFields.svelte';
  import { cloneModels } from './config';
  import { normalizeEffort, sameChoice } from './effort';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

  type Props = {
    run: Run;
    busy?: boolean;
    fieldErrors?: Record<string, string>;
    notices?: Snippet;
    noticeCount?: number;
    onRetry: (models: Models | null) => Promise<boolean> | boolean | void;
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

  let currentRunId = $state(untrack(() => run.id));
  let baseModels = $state<Models>(cloneModels(untrack(() => run.models)));
  let selected = $state<Models>(cloneModels(untrack(() => run.models)));
  let comment = $state(
    getRunDraft(untrack(() => run.id), REVISE_FIELD),
  );
  let formOpen = $state<'models' | 'revise' | null>(null);
  let sending = $state(false);
  let destroyed = false;

  onDestroy(() => {
    destroyed = true;
  });

  $effect(() => {
    const id = run.id;
    untrack(() => {
      if (id !== currentRunId) {
        currentRunId = id;
        baseModels = cloneModels(run.models);
        selected = cloneModels(run.models);
        comment = getRunDraft(id, REVISE_FIELD);
        formOpen = null;
        sending = false;
      }
    });
  });

  let lastFieldErrorKey = '';
  $effect(() => {
    const key = Object.keys(fieldErrors ?? {}).sort().join(',');
    untrack(() => {
      if (key !== '' && key !== lastFieldErrorKey) {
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
    const payload = sameModels(selected, baseModels)
      ? null
      : cloneModels(selected);
    sending = true;
    try {
      await onRetry(payload);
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
  note={modelsDirty ? 'Se usarán los modelos que has cambiado.' : undefined}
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
</style>
