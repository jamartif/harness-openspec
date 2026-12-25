<script module lang="ts">
  let nextSpecDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { ApprovalView, FindingRef } from './api';
  import { clearAnswers, commentWithAnswers } from './answers';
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
    answers?: string[];
    busy?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    onApprove: () => Promise<boolean> | boolean | void;
    onRequestChanges: (
      comment: string,
      skipReview: boolean,
    ) => Promise<boolean> | boolean | void;
    onReview?: () => Promise<boolean> | boolean | void;
    onAnswersCleared?: (runId: string) => void;
    onDismiss?: (
      findings: FindingRef[],
      dismissed: boolean,
    ) => Promise<void> | void;
  };

  let {
    view,
    answers = [],
    busy = false,
    notices,
    noticeCount = 0,
    onApprove,
    onRequestChanges,
    onReview,
    onAnswersCleared,
    onDismiss,
  }: Props = $props();

  const COMMENT_FIELD = 'comment:requestChanges';
  const uid = `spec-decision-${++nextSpecDecisionId}`;

  const initialRunId = untrack(() => view.run.id);
  let currentRunId = $state(initialRunId);
  let comment = $state(getRunDraft(initialRunId, COMMENT_FIELD));
  let marked = $state(
    untrack(() => loadMarked(initialRunId, 'spec', view.run.specReviews ?? [])),
  );
  let formOpen = $state(false);
  let skipReview = $state(false);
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
        marked = loadMarked(id, 'spec', view.run.specReviews ?? []);
        formOpen = false;
        skipReview = false;
        sending = false;
      }
    });
  });

  const disabled = $derived(busy || sending);
  const questions = $derived(view.run.change?.openQuestions ?? []);
  const answeredCount = $derived(
    questions.reduce(
      (count, _, index) =>
        count + ((answers[index] ?? '').trim() !== '' ? 1 : 0),
      0,
    ),
  );
  const hasAnswers = $derived(answeredCount > 0);
  const findings = $derived(
    latestFindings(view.run.specReviews ?? [], view.run.agents ?? []),
  );
  const selected = $derived(
    findings.filter((finding) => marked.includes(findingKey(finding))),
  );
  const spending = $derived(
    spendingText(view.run.calls, { round: true }),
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
    comment.trim() !== '' || selected.length > 0 || hasAnswers,
  );
  const hasDraft = $derived(comment.trim() !== '');
  const requestLabel = $derived(
    hasDraft ? 'Seguir con tu comentario' : 'Pedir cambios',
  );
  const barTitle = $derived.by(() => {
    if (formOpen) return 'Pedir cambios';
    if (hasAnswers) {
      return answeredCount === 1
        ? 'Has respondido a una duda'
        : `Has respondido a ${answeredCount} dudas`;
    }
    return '¿Seguimos con este plan?';
  });
  const barNote = $derived.by(() => {
    if (formOpen) return undefined;
    if (hasAnswers) {
      return 'La propuesta se rehace con tus respuestas. Para aprobarla tal cual, bórralas.';
    }
    return 'Nadie ha tocado tu código todavía.';
  });

  function updateComment(value: string) {
    comment = value;
    setRunDraft(view.run.id, COMMENT_FIELD, value);
  }

  function updateMarked(keys: string[]) {
    marked = keys;
    saveMarked(view.run.id, 'spec', view.run.specReviews ?? [], keys);
  }

  async function openForm() {
    if (disabled) return;
    skipReview = false;
    formOpen = true;
    await tick();
    document.getElementById(`${uid}-comment`)?.focus();
  }

  async function cancelForm() {
    if (sending) return;
    skipReview = false;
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

  async function review() {
    if (disabled || !onReview) return;
    sending = true;
    try {
      await onReview();
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed) sending = false;
    }
  }

  async function sendComment() {
    if (disabled) return;
    if (!canSend) return;
    const message = commentWithFindings(
      commentWithAnswers(comment, questions, answers),
      selected,
    );
    const sentRunId = view.run.id;
    const sentText = comment;
    const sentSkipReview = formOpen && skipReview;
    sending = true;
    let ok = false;
    try {
      const result = await onRequestChanges(message, sentSkipReview);
      ok = result !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed) sending = false;
    }
    if (ok) {
      clearRunDraft(sentRunId, COMMENT_FIELD);
      clearMarked(sentRunId, 'spec');
      clearAnswers(sentRunId);
      onAnswersCleared?.(sentRunId);
      if (!destroyed && view.run.id === sentRunId) {
        if (comment === sentText) comment = '';
        marked = [];
        skipReview = false;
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
    <FindingPicker {findings} {marked} {disabled} onChange={updateMarked} {onDismiss} />
    <div class="field">
      <label for={`${uid}-comment`}>Comentario para pedir cambios</label>
      <textarea
        id={`${uid}-comment`}
        bind:value={comment}
        oninput={(event) => updateComment(event.currentTarget.value)}
        onkeydown={handleKeydown}
      ></textarea>
    </div>
    <div class="skip-review">
      <label class="check-label" for={`${uid}-skip-review`}>
        <input
          id={`${uid}-skip-review`}
          type="checkbox"
          bind:checked={skipReview}
          disabled={disabled}
          aria-describedby={`${uid}-skip-review-hint`}
        />
        <span>No volver a revisarla</span>
      </label>
      <p id={`${uid}-skip-review-hint`} class="hint">
        Para retoques: es más rápido y gasta menos, pero nadie comprobará la
        propuesta nueva.
      </p>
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
    {#if hasAnswers}
      <button
        type="button"
        class="turn"
        onclick={() => void sendComment()}
        disabled={disabled}
      >
        Enviar respuestas
      </button>
    {:else}
      {#if view.run.specUnreviewed}
        <button
          type="button"
          onclick={() => void review()}
          disabled={disabled}
        >
          Revisarla ahora
        </button>
      {/if}
      <button
        type="button"
        class="turn"
        onclick={() => void approve()}
        disabled={disabled}
      >
        Aprobar propuesta
      </button>
    {/if}
  {/if}
{/snippet}

<DecisionBar
  title={barTitle}
  note={barNote}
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
    min-width: 0;
    padding-bottom: 12px;
  }

  .decision-form textarea {
    min-height: 4.5rem;
  }

  .skip-review {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .check-label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-weight: 600;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .check-label input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .skip-review .hint {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .spending {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
