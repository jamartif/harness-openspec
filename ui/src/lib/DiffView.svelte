<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { orderDiffFiles, parseDiff, type DiffFile } from './diff';

  type Props = {
    patch: string;
    openPath?: string | null;
  };

  let { patch, openPath = null }: Props = $props();

  const parsed = $derived(parseDiff(patch));
  const ordered = $derived(orderDiffFiles(parsed.files));
  const totalLines = $derived(
    ordered.reduce((sum, file) => sum + file.lineCount, 0),
  );

  let root = $state<HTMLDivElement | undefined>(undefined);
  let lastPatch = untrack(() => patch);
  let lastOpenPath: string | null = null;
  let openStates = $state<Record<number, boolean>>({});

  $effect(() => {
    const current = patch;
    const requestedPath = openPath ?? null;
    untrack(() => {
      let reset = false;
      if (current !== lastPatch) {
        lastPatch = current;
        openStates = {};
        reset = true;
      }
      if (requestedPath && (reset || requestedPath !== lastOpenPath)) {
        lastOpenPath = requestedPath;
        const index = ordered.findIndex(
          (file) =>
            file.path === requestedPath ||
            file.newPath === requestedPath ||
            file.oldPath === requestedPath,
        );
        if (index >= 0) {
          openStates = { ...openStates, [index]: true };
          void tick().then(() => {
            const element = root?.querySelectorAll<HTMLElement>(
              'details.diff-file',
            )[index];
            if (element && typeof element.scrollIntoView === 'function') {
              element.scrollIntoView({ block: 'start' });
            }
          });
        }
      } else if (!requestedPath) {
        lastOpenPath = null;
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
        : `Modo ${file.oldMode} a ${file.newMode}`;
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

<div class="diff-view" bind:this={root}>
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
          <span class="file-status">
            {#each statusLabels(file) as label, labelIndex (labelIndex)}
              {#if labelIndex > 0}, {/if}{label}
            {/each}
          </span>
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
    gap: 10px;
    min-width: 0;
  }

  .diff-file {
    min-width: 0;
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

  .file-name {
    min-width: 0;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-weight: 650;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .file-status,
  .file-rename,
  .file-mode,
  .line-count {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .file-rename,
  .file-mode {
    color: var(--tinta);
  }

  .line-count {
    margin-left: auto;
  }

  .diff-body {
    overflow-x: auto;
    padding: 6px 0;
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .binary-note {
    margin: 2px 12px 6px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--ojo-f);
    color: var(--ojo);
    font-family: -apple-system, system-ui, sans-serif;
  }

  .diff-preamble {
    overflow-x: auto;
    padding: 6px 0;
    border: 1px solid var(--linea);
    border-radius: 8px;
    background: var(--cod);
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .diff-line {
    display: flex;
    min-width: 0;
    min-height: 1.55em;
    padding: 0 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--tinta);
  }

  .diff-line.add {
    border-left: 3px solid var(--mas);
    background: var(--mas-f);
    color: var(--mas);
  }

  .diff-line.del {
    border-left: 3px solid var(--menos);
    background: var(--menos-f);
    color: var(--menos);
  }

  .diff-line.header,
  .diff-line.meta,
  .diff-line.hunk,
  .diff-line.noNewline {
    color: var(--tenue);
  }

  .diff-line.binary {
    color: var(--ojo);
  }

  .line-text {
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }
</style>
