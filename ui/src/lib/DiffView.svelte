<script lang="ts">
  import { untrack } from 'svelte';
  import { orderDiffFiles, parseDiff, type DiffFile } from './diff';

  type Props = {
    patch: string;
  };

  let { patch }: Props = $props();

  const parsed = $derived(parseDiff(patch));
  const ordered = $derived(orderDiffFiles(parsed.files));
  const totalLines = $derived(
    ordered.reduce((sum, file) => sum + file.lineCount, 0),
  );

  let lastPatch = untrack(() => patch);
  let openStates = $state<Record<number, boolean>>({});

  $effect(() => {
    const current = patch;
    untrack(() => {
      if (current !== lastPatch) {
        lastPatch = current;
        openStates = {};
      }
    });
  });

  function statusLabels(file: DiffFile): string[] {
    const labels: string[] = [];
    if (file.added) labels.push('añadido');
    if (file.deleted) labels.push('eliminado');
    if (file.renamed) labels.push('renombrado');
    if (file.binary) labels.push('binario');
    if (labels.length === 0) {
      if (file.modeChanged) labels.push('permisos cambiados');
      else labels.push('modificado');
    } else if (file.modeChanged) {
      labels.push('permisos cambiados');
    }
    return labels;
  }

  function modeText(file: DiffFile): string | null {
    if (file.oldMode && file.newMode) {
      return file.oldMode === file.newMode
        ? `Modo ${file.oldMode}`
        : `Modo ${file.oldMode} → ${file.newMode}`;
    }
    if (file.newMode) return `Modo ${file.newMode}`;
    if (file.oldMode) return `Modo ${file.oldMode}`;
    return null;
  }

  function startsCollapsed(file: DiffFile): boolean {
    if (totalLines > 5000) return true;
    if (file.lineCount > 2000) return true;
    return file.isSpec;
  }

  function isOpen(index: number, file: DiffFile): boolean {
    const explicit = openStates[index];
    if (explicit !== undefined) return explicit;
    return !startsCollapsed(file);
  }

  function toggle(index: number, file: DiffFile) {
    openStates = { ...openStates, [index]: !isOpen(index, file) };
  }
</script>

<div class="diff-view">
  {#if patch === ''}
    <p class="muted">Sin cambios.</p>
  {:else}
    {#if parsed.preamble.length > 0}
      <div class="diff-preamble" aria-label="Texto sin clasificar">
        {#each parsed.preamble as line, index (index)}
          <div class="diff-line raw">
            <span class="line-text">{line.text}</span>
          </div>
        {/each}
      </div>
    {/if}

    {#each ordered as file, index (index)}
      {@const open = isOpen(index, file)}
      {@const mode = modeText(file)}
      <details class="diff-file" open={open}>
        <summary
          onclick={(event) => {
            event.preventDefault();
            toggle(index, file);
          }}
          aria-expanded={open}
        >
          <span class="file-name">{file.path}</span>
          <span class="file-status">{statusLabels(file).join(' · ')}</span>
          {#if file.renamed && file.oldPath}
            <span class="file-rename">
              Renombrado desde {file.oldPath}
            </span>
          {/if}
          {#if mode}
            <span class="file-mode">{mode}</span>
          {/if}
          <span class="line-count">
            {file.lineCount}
            {file.lineCount === 1 ? 'línea' : 'líneas'}
          </span>
        </summary>
        {#if open}
          <div class="diff-body">
            {#if file.binary}
              <p class="binary-note">
                El contenido de este archivo es binario y no se puede mostrar.
              </p>
            {/if}
            {#each file.lines as line, lineIndex (lineIndex)}
              <div class="diff-line {line.kind}">
                <span class="line-text">{line.text}</span>
              </div>
            {/each}
          </div>
        {/if}
      </details>
    {/each}

    {#if parsed.files.length === 0 && parsed.preamble.length > 0}
      <p class="hint">
        No se reconoció ningún archivo en el diff; se muestra el texto tal cual.
      </p>
    {/if}
  {/if}
</div>

<style>
  .diff-view {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    min-width: 0;
  }

  .diff-file {
    min-width: 0;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.35rem 0.75rem;
    min-width: 0;
    padding: 0.65rem 0.75rem;
    border-radius: 8px;
    cursor: pointer;
    overflow-wrap: anywhere;
    list-style: none;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  details[open] > summary {
    border-bottom: 1px solid var(--border);
    border-radius: 8px 8px 0 0;
  }

  summary::before {
    content: '▸';
    color: var(--muted);
    font-size: 0.85rem;
  }

  details[open] > summary::before {
    content: '▾';
  }

  .file-name {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-weight: 700;
    overflow-wrap: anywhere;
  }

  .file-status,
  .file-rename,
  .file-mode,
  .line-count {
    font-size: 0.9rem;
  }

  .file-rename,
  .file-mode {
    color: var(--text);
  }

  .line-count {
    color: var(--muted);
    margin-left: auto;
  }

  .diff-body {
    overflow-x: auto;
    padding: 0.4rem 0;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
    line-height: 1.45;
  }

  .binary-note {
    margin: 0.25rem 0.75rem 0.5rem;
    padding: 0.5rem 0.65rem;
    border: 1px solid var(--problem);
    border-radius: 6px;
    color: var(--problem);
    font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
  }

  .diff-preamble {
    overflow-x: auto;
    padding: 0.4rem 0;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
  }

  .diff-line {
    display: flex;
    min-width: 0;
    min-height: 1.45em;
    padding: 0 0.75rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }

  .diff-line.add {
    border-left: 3px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
  }

  .diff-line.del {
    border-left: 3px solid var(--error);
    background: color-mix(in srgb, var(--error) 12%, transparent);
    color: var(--error);
  }

  .diff-line.header,
  .diff-line.meta,
  .diff-line.hunk,
  .diff-line.noNewline {
    color: var(--muted);
  }

  .diff-line.binary {
    color: var(--problem);
  }

  .line-text {
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
