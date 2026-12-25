<script lang="ts">
  import type { FailedCheck, PullComment, PullComments } from './api';

  type Props = {
    id: string;
    runId: string;
    loading: boolean;
    result: PullComments | null;
    selected: string[];
    note: string;
    requestText: string;
    disabled?: boolean;
    onToggle: (id: string, checked: boolean) => void;
    onSelectAll: () => void;
    onClearAll: () => void;
    onNoteChange: (value: string) => void;
  };

  let {
    id,
    runId,
    loading,
    result,
    selected,
    note,
    requestText,
    disabled = false,
    onToggle,
    onSelectAll,
    onClearAll,
    onNoteChange,
  }: Props = $props();

  function commentSite(comment: PullComment): string {
    if (comment.path !== null && comment.path !== '') {
      return comment.line !== null
        ? `${comment.path}, línea ${comment.line}`
        : comment.path;
    }
    return comment.kind === 'review' ? 'Revisión' : 'Comentario general';
  }

  function authorName(comment: PullComment): string {
    return comment.author ?? 'Sin autor';
  }

  function checkLogText(check: FailedCheck): string | null {
    if (check.log !== null && check.log !== '') return check.log;
    if (check.summary !== null && check.summary !== '') return check.summary;
    return null;
  }

  const failedChecks = $derived(result?.failedChecks ?? []);
  const checksPending = $derived(result?.checksPending ?? false);
  const hasItems = $derived(
    result !== null &&
      (result.comments.length > 0 || failedChecks.length > 0),
  );

  const allSelected = $derived(
    result !== null &&
      hasItems &&
      result.comments.every((comment) => selected.includes(comment.id)) &&
      failedChecks.every((check) => selected.includes(check.id)),
  );

  const showComments = $derived(
    result !== null && !loading && result.open && hasItems,
  );
</script>

<div class="comments-form" id={`${id}-panel`} tabindex="-1">
  {#if loading || result === null}
    <p class="comments-status" role="status">
      Buscando comentarios y comprobaciones…
    </p>
  {:else if !result.open}
    <p class="comments-status" role="status">
      La pull request ya no está abierta.
    </p>
  {:else}
    {#if result.truncated}
      <p class="comments-warning" role="status">
        Hay comentarios que no caben aquí o están cortados. Míralos en GitHub.
      </p>
    {/if}
    {#if checksPending}
      <p class="comments-warning" role="status">
        Hay comprobaciones en marcha: pueden aparecer más fallos.
      </p>
    {/if}
    {#if !hasItems}
      <p class="comments-status">
        No hay comentarios pendientes ni comprobaciones que fallen.
      </p>
    {:else}
      <div class="comments-toolbar">
        <button
          type="button"
          onclick={allSelected ? onClearAll : onSelectAll}
          {disabled}
        >
          {allSelected ? 'Quitar todos' : 'Elegir todos'}
        </button>
      </div>
      <div class="comments-list">
        <ul class="comment-items">
          {#each failedChecks as check (check.id)}
            {@const detail = checkLogText(check)}
            <li class="comment-item check-item">
              <label class="comment-option">
                <input
                  type="checkbox"
                  checked={selected.includes(check.id)}
                  {disabled}
                  aria-label={`Comprobación ${check.name}, falla en GitHub`}
                  onchange={(event) =>
                    onToggle(check.id, event.currentTarget.checked)}
                />
                <span class="comment-content">
                  <span class="comment-meta">
                    <span class="comment-site check-name">{check.name}</span>
                    {#if check.workflow !== null && check.workflow !== ''}
                      <span class="check-workflow">{check.workflow}</span>
                    {/if}
                    <span class="check-state">falla en GitHub</span>
                  </span>
                </span>
              </label>
              {#if detail !== null}
                <details class="request-preview check-log">
                  <summary>
                    {check.log !== null && check.log !== ''
                      ? 'Ver el final del registro'
                      : 'Ver el resumen'}
                  </summary>
                  <pre>{detail}</pre>
                </details>
              {:else if check.logError}
                <p class="check-missing">No se pudo leer su registro.</p>
              {/if}
            </li>
          {/each}
          {#each result.comments as comment (comment.id)}
            {@const site = commentSite(comment)}
            {@const author = authorName(comment)}
            <li class="comment-item">
              <label class="comment-option">
                <input
                  type="checkbox"
                  checked={selected.includes(comment.id)}
                  {disabled}
                  aria-label={`${site}, ${author}`}
                  onchange={(event) =>
                    onToggle(comment.id, event.currentTarget.checked)}
                />
                <span class="comment-content">
                  <span class="comment-meta">
                    <span class="comment-site">{site}</span>
                    <span class="comment-author">{author}</span>
                    {#if comment.outdated}
                      <span class="comment-outdated">
                        (el código ha cambiado desde el comentario)
                      </span>
                    {/if}
                  </span>
                  <span class="comment-body">{comment.body}</span>
                  {#if comment.replies.length > 0}
                    <span class="comment-replies">
                      {#each comment.replies as reply, index (index)}
                        <span class="comment-reply">
                          {#if reply.author}
                            <span class="reply-author">{reply.author}</span>
                          {/if}
                          <span class="reply-body">{reply.body}</span>
                        </span>
                      {/each}
                    </span>
                  {/if}
                </span>
              </label>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if !result.upToDate}
      <p class="comments-warning" role="status">
        La rama de la pull request tiene otros commits. Si ya subiste una
        corrección, sigue desde ella. Si no, trae esos commits a
        harness/{runId} en tu repositorio y vuelve a intentarlo.
      </p>
    {/if}
    {#if showComments && result.upToDate}
      <div class="field">
        <label for={`${id}-note`}>Algo más que añadir (opcional)</label>
        <textarea
          id={`${id}-note`}
          value={note}
          oninput={(event) => onNoteChange(event.currentTarget.value)}
          {disabled}
        ></textarea>
      </div>
      <details class="request-preview">
        <summary>Ver la petición</summary>
        <pre>{requestText}</pre>
      </details>
    {/if}
  {/if}
</div>

<style>
  .comments-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding-bottom: 12px;
  }

  .comments-form:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .comments-status,
  .comments-warning {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .comments-warning {
    color: var(--ojo);
  }

  .comments-toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .comments-list {
    max-height: 14rem;
    min-width: 0;
    position: relative;
    overflow-y: auto;
    border: 1px solid var(--linea);
    border-radius: 8px;
    background: var(--hoja);
  }

  .comment-items {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .comment-item {
    min-width: 0;
    padding: 8px 10px;
    border-top: 1px solid var(--linea);
  }

  .comment-item:first-child {
    border-top: none;
  }

  .comment-option {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    cursor: pointer;
  }

  .comment-option input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 3px 0 0;
    padding: 0;
  }

  .comment-content {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .comment-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    min-width: 0;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .comment-site {
    font-weight: 600;
  }

  .comment-author,
  .comment-outdated,
  .check-workflow,
  .check-state {
    color: var(--tenue);
  }

  .check-log {
    margin: 4px 0 0 22px;
    min-width: 0;
  }

  .check-missing {
    margin: 4px 0 0 22px;
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .comment-body,
  .reply-body {
    display: block;
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .comment-replies {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding-left: 10px;
    border-left: 2px solid var(--linea);
    color: var(--tenue);
    font-size: 13px;
  }

  .comment-reply {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .reply-author {
    font-size: 12px;
    font-weight: 600;
  }

  .comments-form textarea {
    max-width: 100%;
    min-width: 0;
    height: 3.75rem;
    min-height: 3.75rem;
    max-height: 50vh;
    resize: vertical;
  }

  .request-preview {
    min-width: 0;
  }

  .request-preview summary {
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .request-preview pre {
    max-width: 100%;
    max-height: 12rem;
    margin: 6px 0 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12px/1.45 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    overflow: auto;
    position: relative;
    user-select: text;
  }

  @media (max-height: 600px) {
    .comments-list {
      max-height: 8rem;
    }
  }
</style>
