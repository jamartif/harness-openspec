<script module lang="ts">
  let nextHelpId = 0;
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { ExecCli, Models, Run } from './api';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

  type Props = {
    run: Run;
    busy?: boolean;
    error?: string | null;
    fieldErrors?: Record<string, string>;
    onRetry: (models: Models | null) => Promise<boolean> | boolean | void;
    onRevise?: (comment: string) => Promise<boolean> | boolean | void;
    onOpenSettings?: () => void;
  };

  let {
    run,
    busy = false,
    error = null,
    fieldErrors = {},
    onRetry,
    onRevise,
    onOpenSettings,
  }: Props = $props();

  const uid = `help-panel-${++nextHelpId}`;
  const REVISE_FIELD = 'comment:revise';
  const MODEL_ROLES = [
    { key: 'drafter', label: 'redactar' },
    { key: 'reviewer', label: 'revisar' },
    { key: 'implementer', label: 'implementar' },
  ] as const satisfies ReadonlyArray<{
    key: keyof Models;
    label: string;
  }>;

  function cloneModels(models: Models): Models {
    return {
      drafter: { cli: models.drafter.cli, model: models.drafter.model },
      reviewer: { cli: models.reviewer.cli, model: models.reviewer.model },
      implementer: {
        cli: models.implementer.cli,
        model: models.implementer.model,
      },
    };
  }

  function sameModels(a: Models, b: Models): boolean {
    return MODEL_ROLES.every(
      (role) =>
        a[role.key].cli === b[role.key].cli &&
        a[role.key].model === b[role.key].model,
    );
  }

  let currentRunId = $state(untrack(() => run.id));
  let baseModels = $state<Models>(cloneModels(untrack(() => run.models)));
  let selected = $state<Models>(cloneModels(untrack(() => run.models)));
  let comment = $state(getRunDraft(untrack(() => run.id), REVISE_FIELD));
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
        sending = false;
      }
    });
  });

  const help = $derived(run.help);
  const failedPreparing = $derived(help?.resumePhase.name === 'preparing');
  const canRevise = $derived(help?.resumePhase.name === 'implementing');
  const disabled = $derived(busy || sending);

  function updateCli(role: keyof Models, value: string) {
    selected[role].cli = value as ExecCli;
  }

  function updateModel(role: keyof Models, value: string) {
    selected[role].model = value;
  }

  function errorFor(role: keyof Models): string | undefined {
    return fieldErrors[`models.${role}`];
  }

  function errorId(role: keyof Models): string {
    return `${uid}-error-${role}`;
  }

  function updateComment(value: string) {
    comment = value;
    setRunDraft(run.id, REVISE_FIELD, value);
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
      if (!destroyed && run.id === sentRunId && comment === sentText) {
        comment = '';
      }
    }
  }
</script>

<section class="help-panel" aria-label="Ayuda">
  <h2>Ayuda</h2>

  {#if help}
    <div class="help-block">
      <h3>Motivo</h3>
      <p class="help-reason">{help.reason}</p>
    </div>
    <div class="help-block">
      <h3>Detalle</h3>
      <pre class="help-detail">{help.detail}</pre>
    </div>
  {:else}
    <p class="notice warning">
      La ejecución necesita ayuda, pero no tiene detalle guardado.
    </p>
  {/if}

  {#if failedPreparing}
    <div class="notice preparing-note">
      <p>Se usará la configuración actual del proyecto</p>
      <button type="button" onclick={() => onOpenSettings?.()}>
        Abrir configuración del proyecto
      </button>
    </div>
  {/if}

  <fieldset class="models">
    <legend>Modelos por función</legend>
    {#each MODEL_ROLES as role (role.key)}
      {@const fieldError = errorFor(role.key)}
      <div class="model-row">
        <div class="field">
          <label for={`${uid}-cli-${role.key}`}>
            CLI para {role.label}
          </label>
          <select
            id={`${uid}-cli-${role.key}`}
            value={selected[role.key].cli}
            onchange={(event) => {
              updateCli(role.key, event.currentTarget.value);
            }}
          >
            <option value="claude">Claude</option>
            <option value="opencode">OpenCode</option>
          </select>
        </div>
        <div class="field grow">
          <label for={`${uid}-model-${role.key}`}>
            Modelo para {role.label}
          </label>
          <input
            id={`${uid}-model-${role.key}`}
            type="text"
            value={selected[role.key].model}
            oninput={(event) => {
              updateModel(role.key, event.currentTarget.value);
            }}
            aria-invalid={fieldError ? 'true' : undefined}
            aria-describedby={fieldError ? errorId(role.key) : undefined}
          />
          {#if fieldError}
            <p id={errorId(role.key)} class="field-error">{fieldError}</p>
          {/if}
        </div>
      </div>
    {/each}
  </fieldset>

  {#if error}
    <p class="notice error" role="alert">{error}</p>
  {/if}

  <div class="help-actions">
    <button
      type="button"
      class="primary"
      onclick={() => void retry()}
      disabled={disabled}
    >
      Reintentar
    </button>
  </div>

  {#if canRevise}
    <div class="revise-action">
      <div class="field">
        <label for={`${uid}-revise-comment`}>
          Comentario para corregir la propuesta (opcional)
        </label>
        <textarea
          id={`${uid}-revise-comment`}
          bind:value={comment}
          oninput={(event) => updateComment(event.currentTarget.value)}
        ></textarea>
      </div>
      <button
        type="button"
        onclick={() => void revise()}
        disabled={disabled}
      >
        Corregir la propuesta
      </button>
    </div>
  {/if}
</section>

<style>
  .help-panel {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }

  h2,
  h3 {
    margin: 0;
  }

  h3 {
    margin-bottom: 0.25rem;
    font-size: 1rem;
  }

  .help-block {
    min-width: 0;
  }

  .help-reason {
    margin: 0;
    font-weight: 600;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .help-detail {
    margin: 0;
    padding: 0.75rem;
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .preparing-note p {
    margin: 0 0 0.5rem;
  }

  .models {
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

  .models > legend {
    padding: 0 0.25rem;
    font-weight: 700;
  }

  .model-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.75rem;
    min-width: 0;
  }

  .grow {
    flex: 1 1 14rem;
  }

  .help-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .revise-action {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.6rem;
    min-width: 0;
  }

  .revise-action .field {
    width: 100%;
  }
</style>
