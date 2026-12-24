<script lang="ts">
  import type { ChangedFile } from './api';
  import type { DiffFile } from './diff';

  type Props = {
    files: ChangedFile[];
    stats?: Map<string, Pick<DiffFile, 'addedLines' | 'removedLines'>>;
    /** Sin esta función, los archivos se ven como texto. */
    onOpen?: (path: string) => void;
  };

  let { files, stats = new Map(), onOpen }: Props = $props();

  const STATUS_LABELS: Record<ChangedFile['status'], string> = {
    added: 'añadido',
    modified: 'modificado',
    deleted: 'eliminado',
    renamed: 'renombrado',
  };

  const isDocument = (file: ChangedFile) => file.path.startsWith('openspec/');
  const code = $derived(files.filter((file) => !isDocument(file)));
  const documents = $derived(files.filter(isDocument));

  function statFor(file: ChangedFile) {
    return (
      stats.get(file.path) ??
      (file.oldPath ? stats.get(file.oldPath) : undefined)
    );
  }
</script>

{#snippet details(file: ChangedFile)}
  {@const stat = statFor(file)}
  <code class="file-path">{file.path}</code>
  {#if file.status === 'renamed' && file.oldPath}
    <span class="file-status">renombrado desde {file.oldPath}</span>
  {:else if file.status !== 'modified'}
    <span class="file-status">{STATUS_LABELS[file.status] ?? file.status}</span>
  {/if}
  {#if file.onlyAdditions}
    <span class="file-note">solo añade líneas</span>
  {/if}
  {#if file.binary}
    <span class="file-note">binario: el contenido no se puede mostrar</span>
  {/if}
  {#if stat && stat.addedLines > 0}
    <span class="line-count mas">+{stat.addedLines}</span>
  {/if}
  {#if stat && stat.removedLines > 0}
    <span class="line-count menos">−{stat.removedLines}</span>
  {/if}
{/snippet}

{#snippet list(items: ChangedFile[])}
  <ul class="file-list">
    {#each items as file, index (index)}
      <li>
        {#if onOpen}
          <button type="button" class="file-row" onclick={() => onOpen(file.path)}>
            {@render details(file)}
          </button>
        {:else}
          <div class="file-row">{@render details(file)}</div>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

{#if code.length > 0}
  {@render list(code)}
{/if}
{#if documents.length > 0}
  <details class="spec-files" open={code.length === 0}>
    <summary>
      {documents.length === 1
        ? '1 archivo de OpenSpec'
        : `${documents.length} archivos de OpenSpec`}
    </summary>
    {@render list(documents)}
  </details>
{/if}

<style>
  .file-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  .file-list li {
    min-width: 0;
    border-top: 1px solid var(--linea);
  }

  .file-list li:first-child {
    border-top: 0;
  }

  .file-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: flex-start;
    gap: 4px 10px;
    width: 100%;
    padding: 7px 0;
    border: 0;
    border-radius: 0;
    background: none;
    color: var(--tinta);
    font: inherit;
    font-weight: 400;
    text-align: left;
  }

  button.file-row:hover:not(:disabled) {
    filter: none;
    background: var(--lienzo);
  }

  .file-path {
    flex: 1 1 12rem;
    min-width: 0;
    padding: 0;
    background: none;
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .file-status,
  .file-note {
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .line-count {
    font: 600 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .mas {
    color: var(--mas);
  }

  .menos {
    color: var(--menos);
  }

  .spec-files {
    margin-top: 8px;
    min-width: 0;
  }

  .spec-files summary {
    color: var(--tenue);
    font-size: 13px;
    cursor: pointer;
  }
</style>
