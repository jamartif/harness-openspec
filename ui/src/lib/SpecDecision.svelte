<script module lang="ts">
  let nextSpecDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { ApprovalView } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

  type Props = {
    view: ApprovalView;
    busy?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    onApprove: () => Promise<boolean> | boolean | void;
    onRequestChanges: (
      comment: string,
    ) => Promise<boolean> | boolean | void;
  };

  let {
    view,
    busy = false,
    notices,
    noticeCount = 0,
    onApprove,
    onRequestChanges,
  }: Props = $props();

  const COMMENT_FIELD = 'comment:requestChanges';
  const uid = `spec-decision-${++nextSpecDecisionId}`;

  const initialRunId = untrack(() => view.run.id);
  let currentRunId = $state(initialRunId);
  let comment = $state(getRunDraft(initialRunId, COMMENT_FIELD));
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
        comment = getRunDraft(id, COMMENT_FIELD);
        formOpen = false;
        sending = false;
      }
    });
  });

  const disabled = $derived(busy || sending);
  const hasDraft = $derived(comment.trim() !== '');
  const requestLabel = $derived(
    hasDraft ? 'Seguir con tu comentario' : 'Pedir cambios',
  );

  function updateComment(value: string) {
    comment = value;
    setRunDraft(view.run.id, COMMENT_FIELD, value);
  }

  async function openForm() {
    if (disabled) return;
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
    const trimmed = comment.trim();
    if (trimmed === '') return;
    const sentRunId = view.run.id;
    const sentText = comment;
    sending = true;
    let ok = false;
    try {
      const result = await onRequestChanges(trimmed);
      ok = result !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, COMMENT_FIELD);
      if (!destroyed && view.run.id === sentRunId) {
        if (comment === sentText) comment = '';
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
  <div class="decision-form field">
    <label for={`${uid}-comment`}>Comentario para pedir cambios</label>
    <textarea
      id={`${uid}-comment`}
      bind:value={comment}
      oninput={(event) => updateComment(event.currentTarget.value)}
      onkeydown={handleKeydown}
    ></textarea>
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
      disabled={disabled || comment.trim() === ''}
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
      Aprobar propuesta
    </button>
  {/if}
{/snippet}

<DecisionBar
  title={formOpen ? 'Pedir cambios' : '¿Seguimos con este plan?'}
  note={formOpen
    ? undefined
    : 'Nadie ha tocado tu código todavía.'}
  tone="turn"
  {noticeCount}
  {notices}
  form={formOpen ? formContent : undefined}
  actions={actionsContent}
/>

<style>
  .decision-form {
    padding-bottom: 12px;
  }

  .decision-form textarea {
    min-height: 4.5rem;
  }
</style>
