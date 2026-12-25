<script lang="ts">
  import {
    canCreatePullRequest,
    pullRequestBodyError,
    pullRequestTitleError,
  } from './pullRequest';

  type Props = {
    id: string;
    title: string;
    body: string;
    draft: boolean;
    repo: string;
    base: string;
    head: string;
    disabled?: boolean;
    onTitleChange: (value: string) => void;
    onBodyChange: (value: string) => void;
    onDraftChange: (value: boolean) => void;
    onSubmit: () => void;
  };

  let {
    id,
    title,
    body,
    draft,
    repo,
    base,
    head,
    disabled = false,
    onTitleChange,
    onBodyChange,
    onDraftChange,
    onSubmit,
  }: Props = $props();

  const titleError = $derived(pullRequestTitleError(title));
  const bodyError = $derived(pullRequestBodyError(body));
  const canCreate = $derived(canCreatePullRequest(title, body));

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' || (!event.metaKey && !event.ctrlKey)) return;
    event.preventDefault();
    if (!disabled && canCreate) onSubmit();
  }
</script>

<div class="decision-form">
  <div class="field">
    <label for={`${id}-title`}>Título</label>
    <input
      id={`${id}-title`}
      type="text"
      value={title}
      oninput={(event) => onTitleChange(event.currentTarget.value)}
      onkeydown={handleKeydown}
      disabled={disabled}
      aria-invalid={titleError ? 'true' : undefined}
      aria-describedby={titleError ? `${id}-title-error` : undefined}
    />
    {#if titleError}
      <p class="field-error" id={`${id}-title-error`}>{titleError}</p>
    {/if}
  </div>
  <div class="field">
    <label for={`${id}-body`}>Descripción</label>
    <textarea
      id={`${id}-body`}
      value={body}
      oninput={(event) => onBodyChange(event.currentTarget.value)}
      onkeydown={handleKeydown}
      disabled={disabled}
      aria-invalid={bodyError ? 'true' : undefined}
      aria-describedby={bodyError ? `${id}-body-error` : undefined}
    ></textarea>
    {#if bodyError}
      <p class="field-error" id={`${id}-body-error`}>{bodyError}</p>
    {/if}
  </div>
  <div class="draft-field">
    <label class="check-label" for={`${id}-draft`}>
      <input
        id={`${id}-draft`}
        type="checkbox"
        checked={draft}
        onchange={(event) => onDraftChange(event.currentTarget.checked)}
        disabled={disabled}
      />
      <span>Crear como borrador</span>
    </label>
  </div>
  <p class="hint publish-line">
    Se publicará en {repo}, de {head} a {base}, con tu sesión de GitHub.
  </p>
</div>

<style>
  .decision-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding-bottom: 12px;
  }

  .decision-form input,
  .decision-form textarea {
    max-width: 100%;
    min-width: 0;
  }

  .decision-form textarea {
    height: 14rem;
    min-height: 14rem;
    max-height: 50vh;
    position: relative;
    overflow-y: auto;
    resize: vertical;
  }

  .draft-field {
    min-width: 0;
  }

  .check-label {
    display: inline-flex;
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

  .publish-line {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
