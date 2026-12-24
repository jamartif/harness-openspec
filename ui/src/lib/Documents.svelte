<script lang="ts">
  import type { Document } from './api';
  import Markdown from './Markdown.svelte';

  type Props = {
    /** Con `title` no es un archivo: se muestra ese rótulo y su Markdown. */
    documents: (Document & { title?: string })[];
  };

  let { documents }: Props = $props();
</script>

{#if documents.length === 0}
  <p class="muted">No hay documentos.</p>
{:else}
  <div class="documents">
    {#each documents as document, index (document.path)}
      <details class="document-item" open={index === 0}>
        <summary>
          {#if document.title}
            <strong>{document.title}</strong>
          {:else}
            <code class="document-path">{document.path}</code>
          {/if}
        </summary>
        <div class="document-content">
          {#if document.title || document.path.endsWith('.md')}
            <Markdown source={document.content} />
          {:else}
            <pre>{document.content}</pre>
          {/if}
        </div>
      </details>
    {/each}
  </div>
{/if}

<style>
  pre {
    margin: 0;
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .documents {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .document-item {
    min-width: 0;
    border-top: 1px solid var(--linea);
  }

  .document-item:first-child {
    border-top: 0;
  }

  summary {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    padding: 10px 0;
    cursor: pointer;
    overflow-wrap: anywhere;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary::before {
    content: '▸';
    flex: none;
    color: var(--tenue);
    font-size: 12px;
  }

  details[open] > summary::before {
    content: '▾';
  }

  .document-path {
    min-width: 0;
    padding: 0;
    background: none;
    color: var(--tinta);
    font: 600 13px/1.4 ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
  }

  .document-content {
    min-width: 0;
    padding: 2px 0 14px 16px;
  }
</style>
