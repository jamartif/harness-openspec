<script module lang="ts">
  let nextDialogId = 0;
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  type Props = {
    open: boolean;
    title: string;
    confirmLabel?: string;
    cancelLabel?: string;
    danger?: boolean;
    busy?: boolean;
    error?: string | null;
    onConfirm: () => void;
    onCancel: () => void;
    children?: Snippet;
  };

  let {
    open,
    title,
    confirmLabel = 'Confirmar',
    cancelLabel = 'Cancelar',
    danger = false,
    busy = false,
    error = null,
    onConfirm,
    onCancel,
    children,
  }: Props = $props();

  const titleId = `confirm-dialog-title-${++nextDialogId}`;
  let dialog = $state<HTMLDialogElement | undefined>(undefined);

  $effect(() => {
    if (!open) return;
    const element = dialog;
    if (element && !element.open) {
      element.showModal();
    }
  });

  function cancel() {
    if (busy) return;
    onCancel();
  }
</script>

{#if open}
  <dialog
    bind:this={dialog}
    class="confirm-dialog"
    aria-labelledby={titleId}
    aria-modal="true"
    oncancel={(event) => {
      event.preventDefault();
      cancel();
    }}
  >
    <h2 id={titleId}>{title}</h2>
    {#if children}
      <div class="dialog-body">{@render children()}</div>
    {/if}
    {#if error}
      <p class="notice error" role="alert">{error}</p>
    {/if}
    <div class="dialog-actions">
      <button type="button" onclick={cancel} disabled={busy}>
        {cancelLabel}
      </button>
      <button
        type="button"
        class:danger
        class:primary={!danger}
        onclick={onConfirm}
        disabled={busy}
      >
        {confirmLabel}
      </button>
    </div>
  </dialog>
{/if}

<style>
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

  .dialog-body {
    margin-bottom: 0.75rem;
  }

  .dialog-body :global(p) {
    margin: 0 0 0.5rem;
  }

  .dialog-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.75rem;
  }
</style>
