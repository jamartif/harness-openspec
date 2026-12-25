<script module lang="ts">
  let nextResultDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { ApprovalView, FindingRef } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';
  import FindingPicker from './FindingPicker.svelte';
  import {
    clearMarked,
    commentWithFindings,
    findingKey,
    loadMarked,
    saveMarked,
  } from './findings';
  import { latestFindings } from './Reviews.svelte';
  import { spendingText } from './spending';

  type Props = {
    view: ApprovalView;
    busy?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    onApprove: () => Promise<boolean> | boolean | void;
    onRequestChanges: (
      scope: 'code' | 'spec',
      comment: string,
    ) => Promise<boolean> | boolean | void;
    onDismiss?: (
      findings: FindingRef[],
      dismissed: boolean,
    ) => Promise<void> | void;
  };

  let {
    view,
    busy = false,
    notices,
    noticeCount = 0,
    onApprove,
    onRequestChanges,
    onDismiss,
  }: Props = $props();

  const CODE_FIELD = 'comment:adjustCode';
  const SPEC_FIELD = 'comment:changeSpec';
  const uid = `result-decision-${++nextResultDecisionId}`;

  const initialRunId = untrack(() => view.run.id);
  let currentRunId = $state(initialRunId);
  let codeComment = $state(getRunDraft(initialRunId, CODE_FIELD));
  let specComment = $state(getRunDraft(initialRunId, SPEC_FIELD));
  let marked = $state(
    untrack(() => loadMarked(initialRunId, 'code', view.run.diffReviews ?? [])),
  );
  let scope = $state<'code' | 'spec'>('code');
  let formOpen = $state(false);
  let sending = $state(false);
  let destroyed = false;

  onDestroy(() => {
    destroyed = true;
  });

  $effect(() => {
    const id = view.run.id;
    untrack(() => {
      if (id !== currentRunId) {
        currentRunId = id;
        codeComment = getRunDraft(id, CODE_FIELD);
        specComment = getRunDraft(id, SPEC_FIELD);
        marked = loadMarked(id, 'code', view.run.diffReviews ?? []);
        scope = 'code';
        formOpen = false;
        sending = false;
      }
    });
  });

  const disabled = $derived(busy || sending);
  const activeComment = $derived(
    scope === 'code' ? codeComment : specComment,
  );
  const findings = $derived(
    latestFindings(view.run.diffReviews ?? [], view.run.agents ?? []),
  );
  const selected = $derived(
    findings.filter((finding) => marked.includes(findingKey(finding))),
  );
  const spending = $derived(
    spendingText(view.run.calls, { round: false }),
  );

  $effect(() => {
    const id = view.run.id;
    const keys = new Set(findings.map((finding) => findingKey(finding)));
    const current = marked;
    untrack(() => {
      if (id !== currentRunId) return;
      const kept = current.filter((key) => keys.has(key));
      if (kept.length !== current.length) updateMarked(kept);
    });
  });
  const canSend = $derived(
    activeComment.trim() !== '' || (scope === 'code' && selected.length > 0),
  );
  const hasDraft = $derived(
    codeComment.trim() !== '' || specComment.trim() !== '',
  );
  const requestLabel = $derived(
    hasDraft ? 'Seguir con tu comentario' : 'Pedir cambios',
  );

  function updateCodeComment(value: string) {
    codeComment = value;
    setRunDraft(view.run.id, CODE_FIELD, value);
  }

  function updateSpecComment(value: string) {
    specComment = value;
    setRunDraft(view.run.id, SPEC_FIELD, value);
  }

  function updateActiveComment(value: string) {
    if (scope === 'code') updateCodeComment(value);
    else updateSpecComment(value);
  }

  function updateMarked(keys: string[]) {
    marked = keys;
    saveMarked(view.run.id, 'code', view.run.diffReviews ?? [], keys);
  }

  async function openForm() {
    if (disabled) return;
    const onlySpec =
      codeComment.trim() === '' &&
      selected.length === 0 &&
      specComment.trim() !== '';
    scope = onlySpec ? 'spec' : 'code';
    formOpen = true;
    await tick();
    document.getElementById(`${uid}-comment`)?.focus();
  }

  async function cancelForm() {
    if (sending) return;
    formOpen = false;
    await tick();
    document.getElementById(`${uid}-request`)?.focus();
  }

  async function approve() {
    if (disabled) return;
    sending = true;
    try {
      await onApprove();
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed) sending = false;
    }
  }

  async function sendComment() {
    if (disabled) return;
    const text = scope === 'code' ? codeComment : specComment;
    if (!canSend) return;
    const message =
      scope === 'code' ? commentWithFindings(text, selected) : text.trim();
    const field = scope === 'code' ? CODE_FIELD : SPEC_FIELD;
    const sentScope = scope;
    const sentRunId = view.run.id;
    const sentText = text;
    sending = true;
    let ok = false;
    try {
      const response = await onRequestChanges(sentScope, message);
      ok = response !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, field);
      if (sentScope === 'code') clearMarked(sentRunId, 'code');
      if (!destroyed && view.run.id === sentRunId) {
        if (sentScope === 'code' && codeComment === sentText) codeComment = '';
        if (sentScope === 'spec' && specComment === sentText) specComment = '';
        if (sentScope === 'code') marked = [];
        formOpen = false;
      }
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      void sendComment();
    }
  }
</script>

{#snippet formContent()}
  <div class="decision-form">
    <fieldset class="scope-options">
      <legend>Tipo de cambio</legend>
      <label class="radio-option">
        <input
          type="radio"
          name={`${uid}-scope`}
          value="code"
          checked={scope === 'code'}
          onchange={() => (scope = 'code')}
        />
        <span>Ajustar el código</span>
      </label>
      <label class="radio-option">
        <input
          type="radio"
          name={`${uid}-scope`}
          value="spec"
          checked={scope === 'spec'}
          onchange={() => (scope = 'spec')}
        />
        <span>Cambiar lo especificado</span>
        <span class="scope-hint">
          Vuelve a la propuesta y tendrás que aprobarla otra vez.
        </span>
      </label>
    </fieldset>
    {#if scope === 'code'}
      <FindingPicker {findings} {marked} {disabled} onChange={updateMarked} {onDismiss} />
    {/if}
    <div class="field comment-field">
      <label for={`${uid}-comment`}>
        {scope === 'code'
          ? 'Comentario para ajustar el código'
          : 'Comentario para cambiar lo especificado'}
      </label>
      <textarea
        id={`${uid}-comment`}
        value={activeComment}
        oninput={(event) => updateActiveComment(event.currentTarget.value)}
        onkeydown={handleKeydown}
      ></textarea>
    </div>
    {#if spending.length > 0}
      <p class="hint spending">{spending.join(' ')}</p>
    {/if}
  </div>
{/snippet}

{#snippet actionsContent()}
  {#if formOpen}
    <button
      type="button"
      onclick={() => void cancelForm()}
      disabled={disabled}
    >
      Cancelar
    </button>
    <button
      type="button"
      class="turn"
      onclick={() => void sendComment()}
      disabled={disabled || !canSend}
    >
      Enviar
    </button>
  {:else}
    <button
      type="button"
      id={`${uid}-request`}
      onclick={() => void openForm()}
      disabled={disabled}
    >
      {requestLabel}
    </button>
    <button
      type="button"
      class="turn"
      onclick={() => void approve()}
      disabled={disabled}
    >
      Crear la rama
    </button>
  {/if}
{/snippet}

<DecisionBar
  title={formOpen ? 'Pedir cambios' : '¿Lo entregamos?'}
  note={formOpen
    ? undefined
    : `Se crea la rama harness/${view.run.id} en tu repositorio. Sin push ni merge.`}
  tone="turn"
  {noticeCount}
  {notices}
  form={formOpen ? formContent : undefined}
  actions={actionsContent}
/>

<style>
  .decision-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 12px;
    min-width: 0;
  }

  .scope-options {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 14px;
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  .scope-options legend {
    width: 100%;
    padding: 0;
    margin-bottom: 2px;
    font-weight: 600;
  }

  .radio-option {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    cursor: pointer;
  }

  .radio-option input {
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .scope-hint {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .comment-field textarea {
    min-height: 4.5rem;
  }

  .spending {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
