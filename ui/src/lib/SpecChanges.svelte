<script lang="ts">
  import type { SpecChange } from './api';
  import { lineDiff, type LineDiffEntry } from './diff';

  type Props = {
    specChanges?: SpecChange[] | null;
  };

  let { specChanges = [] }: Props = $props();

  const changes = $derived(
    Array.isArray(specChanges)
      ? specChanges.filter((item): item is SpecChange => item != null)
      : [],
  );

  function countKind(lines: LineDiffEntry[], kind: 'del' | 'add'): number {
    return lines.filter(
      (line) => line.kind === kind && line.text.trim() !== '',
    ).length;
  }

  function summaryText(change: SpecChange): string {
    if (change.kind === 'removed') return 'se quita entero';
    const lines = lineDiff(change.before ?? '', change.after ?? '');
    const removed = countKind(lines, 'del');
    const added = countKind(lines, 'add');
    const parts: string[] = [];
    if (removed > 0) {
      parts.push(
        removed === 1 ? 'se quita 1 línea' : `se quitan ${removed} líneas`,
      );
    }
    if (added > 0) {
      parts.push(added === 1 ? 'se añade 1 línea' : `se añaden ${added} líneas`);
    }
    return parts.join(' y ');
  }

  function opensByDefault(change: SpecChange): boolean {
    if (change.kind === 'removed') return true;
    const lines = lineDiff(change.before ?? '', change.after ?? '');
    return countKind(lines, 'del') > 0;
  }
</script>

{#if changes.length > 0}
  <section class="spec-changes">
    <h2>Qué cambia en las especificaciones</h2>
    <ul class="change-list">
      {#each changes as change, index (index)}
        {@const lines = lineDiff(change.before ?? '', change.after ?? '')}
        <li class="change-item">
          <details open={opensByDefault(change)}>
            <summary>
              <span class="change-requirement">{change.requirement}</span>
              <span class="change-capability">{change.capability}</span>
              <span class="change-count">{summaryText(change)}</span>
            </summary>
            <div class="change-body">
              {#each lines as line, lineIndex (lineIndex)}
                <div class="spec-line {line.kind}">
                  {#if line.kind === 'del'}
                    <span class="visually-hidden">Quitada:</span>
                    <span class="mark" aria-hidden="true">-</span>
                  {:else if line.kind === 'add'}
                    <span class="visually-hidden">Añadida:</span>
                    <span class="mark" aria-hidden="true">+</span>
                  {:else}
                    <span class="mark" aria-hidden="true"> </span>
                  {/if}
                  <span class="line-text">{line.text}</span>
                </div>
              {/each}
            </div>
          </details>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .spec-changes {
    min-width: 0;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
    letter-spacing: normal;
  }

  .change-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .change-item,
  details {
    min-width: 0;
  }

  details {
    border: 1px solid var(--linea);
    border-radius: 8px;
    background: var(--hoja);
  }

  summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
    padding: 9px 12px;
    border-radius: 8px;
    cursor: pointer;
    overflow-wrap: anywhere;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  details[open] > summary {
    border-bottom: 1px solid var(--linea);
    border-radius: 8px 8px 0 0;
  }

  summary::before {
    content: '▸';
    color: var(--tenue);
    font-size: 12px;
  }

  details[open] > summary::before {
    content: '▾';
  }

  .change-requirement {
    min-width: 0;
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  .change-capability,
  .change-count {
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .change-body {
    padding: 6px 0;
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    min-width: 0;
  }

  .spec-line {
    display: flex;
    align-items: flex-start;
    min-width: 0;
    min-height: 1.55em;
    padding: 0 12px;
    border-left: 3px solid transparent;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--tinta);
  }

  .spec-line.add {
    border-left-color: var(--mas);
    background: var(--mas-f);
  }

  .spec-line.del {
    border-left-color: var(--menos);
    background: var(--menos-f);
  }

  .mark {
    flex: none;
    width: 1ch;
    margin-right: 0.6ch;
    color: var(--tenue);
    user-select: none;
  }

  .spec-line.add .mark {
    color: var(--mas);
  }

  .spec-line.del .mark {
    color: var(--menos);
  }

  .line-text {
    flex: 1;
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }
</style>
