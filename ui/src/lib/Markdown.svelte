<script lang="ts">
  import {
    parseMarkdown,
    type InlineNode,
    type ListItem,
  } from './markdown';

  type Props = {
    source: string;
    headingOffset?: number;
  };

  let { source, headingOffset = 1 }: Props = $props();

  const blocks = $derived(parseMarkdown(source));
</script>

{#snippet inlineNodes(nodes: InlineNode[])}
  {#each nodes as node, index (index)}
    {#if node.type === 'text'}
      {node.text}
    {:else if node.type === 'code'}
      <code class="md-code-inline">{node.text}</code>
    {:else}
      <strong>{@render inlineNodes(node.children)}</strong>
    {/if}
  {/each}
{/snippet}

{#snippet listItemContent(item: ListItem)}
  {#if item.checked !== null}
    <input
      type="checkbox"
      disabled
      checked={item.checked}
      aria-label={item.checked ? 'Hecha' : 'Pendiente'}
    />
  {/if}
  {@render inlineNodes(item.inline)}
{/snippet}

<div class="markdown">
  {#each blocks as block, index (index)}
    {#if block.type === 'heading'}
      {@const level = Math.min(
        6,
        Math.max(1, block.level + headingOffset),
      )}
      {#if level === 1}
        <h1>{@render inlineNodes(block.inline)}</h1>
      {:else if level === 2}
        <h2>{@render inlineNodes(block.inline)}</h2>
      {:else if level === 3}
        <h3>{@render inlineNodes(block.inline)}</h3>
      {:else if level === 4}
        <h4>{@render inlineNodes(block.inline)}</h4>
      {:else if level === 5}
        <h5>{@render inlineNodes(block.inline)}</h5>
      {:else}
        <h6>{@render inlineNodes(block.inline)}</h6>
      {/if}
    {:else if block.type === 'paragraph'}
      <p>{@render inlineNodes(block.inline)}</p>
    {:else if block.type === 'code'}
      <pre class="md-code-block"><code>{block.text}</code></pre>
    {:else if block.type === 'list'}
      {#if block.ordered}
        <ol start={block.start}>
          {#each block.items as item, itemIndex (itemIndex)}
            <li class:task={item.checked !== null}>
              {@render listItemContent(item)}
              {#if item.sublist}
                {#if item.sublist.ordered}
                  <ol>
                    {#each item.sublist.items as nested, nestedIndex (nestedIndex)}
                      <li class:task={nested.checked !== null}>
                        {@render listItemContent(nested)}
                      </li>
                    {/each}
                  </ol>
                {:else}
                  <ul>
                    {#each item.sublist.items as nested, nestedIndex (nestedIndex)}
                      <li class:task={nested.checked !== null}>
                        {@render listItemContent(nested)}
                      </li>
                    {/each}
                  </ul>
                {/if}
              {/if}
            </li>
          {/each}
        </ol>
      {:else}
        <ul>
          {#each block.items as item, itemIndex (itemIndex)}
            <li class:task={item.checked !== null}>
              {@render listItemContent(item)}
              {#if item.sublist}
                {#if item.sublist.ordered}
                  <ol>
                    {#each item.sublist.items as nested, nestedIndex (nestedIndex)}
                      <li class:task={nested.checked !== null}>
                        {@render listItemContent(nested)}
                      </li>
                    {/each}
                  </ol>
                {:else}
                  <ul>
                    {#each item.sublist.items as nested, nestedIndex (nestedIndex)}
                      <li class:task={nested.checked !== null}>
                        {@render listItemContent(nested)}
                      </li>
                    {/each}
                  </ul>
                {/if}
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    {:else if block.type === 'table'}
      <div class="md-table-wrap">
        <table class="md-table">
          <thead>
            <tr>
              {#each block.head as cell, cellIndex (cellIndex)}
                <th scope="col">{@render inlineNodes(cell)}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each block.rows as row, rowIndex (rowIndex)}
              <tr>
                {#each row as cell, cellIndex (cellIndex)}
                  <td>{@render inlineNodes(cell)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/each}
</div>

<style>
  .markdown {
    min-width: 0;
    max-width: 62ch;
    color: var(--tinta);
    font: 15.5px/1.6 ui-serif, 'New York', Georgia, serif;
    overflow-wrap: anywhere;
  }

  .markdown > :last-child {
    margin-bottom: 0;
  }

  .markdown p {
    margin: 0 0 14px;
  }

  .markdown h1,
  .markdown h2,
  .markdown h3,
  .markdown h4,
  .markdown h5,
  .markdown h6 {
    margin: 14px 0 4px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
    letter-spacing: normal;
  }

  .markdown > :first-child {
    margin-top: 0;
  }

  .markdown strong {
    font-weight: 650;
  }

  .md-code-inline {
    padding: 1px 3px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--tinta) 7%, transparent);
    font: 12.5px/1.5 ui-monospace, Menlo, monospace;
    overflow-wrap: anywhere;
  }

  .md-code-block {
    max-width: 100%;
    margin: 0 0 14px;
    padding: 12px;
    border-radius: 6px;
    background: var(--cod);
    overflow-x: auto;
  }

  .md-code-block code {
    padding: 0;
    border-radius: 0;
    background: none;
    font: 12.5px/1.55 ui-monospace, Menlo, monospace;
    white-space: pre;
  }

  .markdown ul,
  .markdown ol {
    margin: 0 0 14px;
    padding-left: 1.4em;
  }

  .markdown li {
    margin: 2px 0;
  }

  .markdown li > ul,
  .markdown li > ol {
    margin: 2px 0;
  }

  .markdown li.task {
    list-style: none;
  }

  .markdown input[type='checkbox'] {
    width: auto;
    min-height: 0;
    margin: 0 6px 0 0;
    padding: 0;
    accent-color: var(--tinta);
    vertical-align: middle;
  }

  .md-table-wrap {
    max-width: 100%;
    margin: 0 0 14px;
    overflow-x: auto;
  }

  .md-table {
    width: 100%;
    border-collapse: collapse;
    font: 13px/1.5 -apple-system, system-ui, sans-serif;
  }

  .md-table th,
  .md-table td {
    padding: 6px 8px;
    border: 1px solid var(--linea);
    text-align: left;
    vertical-align: top;
  }

  .md-table th {
    background: var(--lienzo);
    font-weight: 600;
  }
</style>
