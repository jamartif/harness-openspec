<script lang="ts">
  import { parseInline, type InlineNode } from './markdown';

  type Props = { text: string };

  let { text }: Props = $props();

  const nodes = $derived(parseInline(text));
</script>

<!-- Sin saltos entre etiquetas: quien lo usa puede conservar los espacios. -->
{#snippet inline(items: InlineNode[])}{#each items as node, index (index)}{#if node.type === 'text'}{node.text}{:else if node.type === 'code'}<code>{node.text}</code>{:else}<strong>{@render inline(node.children)}</strong>{/if}{/each}{/snippet}{@render inline(nodes)}

<style>
  code {
    padding: 1px 3px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--tinta) 7%, transparent);
    font: 12.5px/1.5 ui-monospace, Menlo, monospace;
    overflow-wrap: anywhere;
  }
</style>
