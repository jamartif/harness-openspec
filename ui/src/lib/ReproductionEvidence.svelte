<script module lang="ts">
  let nextEvidenceId = 0;
</script>

<script lang="ts">
  import type { CheckResult, Reproduction } from './api';

  type Props = {
    reproduction: Reproduction;
    resultChecks?: CheckResult[];
    reproductionChanged?: boolean;
    headingLevel?: 3 | 4;
  };

  let {
    reproduction,
    resultChecks = [],
    reproductionChanged = false,
    headingLevel = 4,
  }: Props = $props();

  const titleId = `reproduction-evidence-${++nextEvidenceId}`;
  const checks = $derived(reproduction.checks ?? []);
  const testFiles = $derived(reproduction.testFiles ?? []);

  function finalState(name: string): CheckResult | null {
    return resultChecks.find((check) => check.name === name) ?? null;
  }
</script>

<section class="reproduction-evidence" aria-labelledby={titleId}>
  {#if headingLevel === 3}
    <h3 id={titleId}>Reproducción</h3>
  {:else}
    <h4 id={titleId}>Reproducción</h4>
  {/if}

  {#if reproductionChanged}
    <p class="notice warning reproduction-changed" role="status">
      El test cambió después de reproducir el bug: esta salida ya no demuestra
      el arreglo.
    </p>
  {:else if checks.length === 0}
    <p class="muted">Sin comprobaciones de reproducción.</p>
  {:else}
    <ul class="reproduction-checks">
      {#each checks as check, index (index)}
        {@const final = finalState(check.name)}
        <li class="reproduction-check">
          <p class="reproduction-line">
            Antes del arreglo fallaba «{check.name}»:
          </p>
          <details class="output-details">
            <summary>Ver salida</summary>
            {#if (check.outputTail ?? '').trim() !== ''}
              <pre class="check-output">{check.outputTail}</pre>
            {:else}
              <p class="hint">Sin salida.</p>
            {/if}
          </details>
          <p class="final-state">
            {#if final}
              Ahora: {final.passed ? 'Correcta' : 'Fallida'}{#if final.timedOut}
                · agotó el tiempo{/if}
            {:else}
              Ahora: sin resultado
            {/if}
          </p>
        </li>
      {/each}
    </ul>
  {/if}

  {#if testFiles.length === 0}
    <p class="notice warning test-files-empty" role="status">
      El test está dentro de un archivo de código: comprueba en el diff que el
      arreglo no lo cambia.
    </p>
  {/if}
</section>

<style>
  .reproduction-evidence {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-width: 0;
  }

  h3,
  h4 {
    margin: 0;
  }

  .reproduction-checks {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .reproduction-check {
    min-width: 0;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  .reproduction-line,
  .final-state {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .reproduction-line {
    font-weight: 600;
  }

  .final-state {
    margin-top: 0.35rem;
  }

  .output-details {
    margin-top: 0.35rem;
    min-width: 0;
  }

  summary {
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .check-output {
    margin: 0.4rem 0 0;
    padding: 0.6rem;
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .notice {
    margin: 0;
  }
</style>
