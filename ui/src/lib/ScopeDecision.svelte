<script module lang="ts">
  let nextScopeDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { ScopeInput, Scoping } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import { getRunDraft, setRunDraft } from './drafts';
  import {
    scopeChangeComment,
    scopeCommentField,
    type ScopeSelection,
  } from './scope';

  type Props = {
    runId: string;
    scoping: Scoping;
    selection: ScopeSelection;
    busy?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    onDecide: (input: ScopeInput) => Promise<boolean> | boolean;
  };

  let {
    runId,
    scoping,
    selection,
    busy = false,
    notices,
    noticeCount = 0,
    onDecide,
  }: Props = $props();

  const uid = `scope-decision-${++nextScopeDecisionId}`;

  // El padre vuelve a crear el componente con cada ejecución y revisión.
  let comment = $state(
    untrack(() => getRunDraft(runId, scopeCommentField(scoping.revision))),
  );
  let formOpen = $state(false);
  let sending = $state(false);
  let destroyed = false;

  onDestroy(() => {
    destroyed = true;
  });

  const disabled = $derived(busy || sending);

  function updateComment(value: string) {
    comment = value;
    setRunDraft(runId, scopeCommentField(scoping.revision), value);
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

  async function decide(input: ScopeInput) {
    if (disabled) return;
    sending = true;
    try {
      await onDecide(input);
    } finally {
      if (!destroyed) sending = false;
    }
  }

  function approve() {
    void decide({
      kind: 'approve',
      revision: scoping.revision,
      alternative: selection.alternative,
      answers: scoping.proposal.questions.map(
        (_, index) => selection.answers[index]?.trim() ?? '',
      ),
      comment: '',
    });
  }

  function requestChanges() {
    if (comment.trim() === '') return;
    void decide({
      kind: 'requestChanges',
      revision: scoping.revision,
      comment: scopeChangeComment(comment, scoping.proposal, selection),
    });
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      requestChanges();
    }
  }
</script>

{#snippet formContent()}
  <div class="decision-form field">
    <label for={`${uid}-comment`}>Comentario para pedir otro alcance</label>
    <textarea
      id={`${uid}-comment`}
      value={comment}
      oninput={(event) => updateComment(event.currentTarget.value)}
      onkeydown={handleKeydown}
    ></textarea>
  </div>
{/snippet}

{#snippet actionsContent()}
  {#if formOpen}
    <button type="button" onclick={() => void cancelForm()} {disabled}>
      Cancelar
    </button>
    <button
      type="button"
      class="turn"
      onclick={requestChanges}
      disabled={disabled || comment.trim() === ''}
    >
      Enviar
    </button>
  {:else}
    <button
      type="button"
      id={`${uid}-request`}
      onclick={() => void openForm()}
      {disabled}
    >
      Pedir otro alcance
    </button>
    <button type="button" class="turn" onclick={approve} {disabled}>
      Aprobar alcance
    </button>
  {/if}
{/snippet}

<DecisionBar
  title={formOpen ? 'Pedir otro alcance' : '¿Es esto lo que quieres?'}
  note={formOpen ? undefined : 'Todavía no se ha redactado nada.'}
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
