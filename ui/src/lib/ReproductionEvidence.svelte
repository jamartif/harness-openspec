<script module lang="ts">
  let nextEvidenceId = 0;
</script>

<script lang="ts">
  import type { CheckResult, Reproduction } from './api';

  type Props = {
    reproduction: Reproduction;
    resultChecks?: CheckResult[];
    reproductionChanged?: boolean;
    headingLevel?: 2 | 3;
  };

  let {
    reproduction,
    resultChecks = [],
    reproductionChanged = false,
    headingLevel = 2,
  }: Props = $props();

  const titleId = `reproduction-evidence-${++nextEvidenceId}`;
  const checks = $derived(reproduction.checks ?? []);
  const testFiles = $derived(reproduction.testFiles ?? []);

  function finalState(name: string): CheckResult | null {
    return resultChecks.find((check) => check.name === name) ?? null;
  }

  function lastLines(text: string | undefined | null): string[] {
    const normalized = (text ?? '').replace(/\r\n/g, '\n').replace(/\r/g, '\n');
    if (normalized === '') return [];
    const lines = normalized.split('\n');
    if (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
    return lines.slice(-6);
  }

  const allPass = $derived(
    checks.length > 0 &&
      checks.every((check) => finalState(check.name)?.passed === true),
  );

  const heading = $derived(
    allPass && !reproductionChanged
      ? 'La prueba de que está arreglado'
      : 'La prueba del arreglo',
  );
</script>

<section class="reproduction-evidence" aria-labelledby={titleId}>
  {#if headingLevel === 3}
    <h3 id={titleId}>{heading}</h3>
  {:else}
    <h2 id={titleId}>{heading}</h2>
  {/if}

  {#if reproductionChanged}
    <p class="notice warning reproduction-changed" role="status">
      El test cambió después de reproducir el bug: esta salida ya no demuestra
      el arreglo.
    </p>
  {:else if checks.length === 0}
    <p class="muted">Sin comprobaciones de reproducción.</p>
  {:else}
    <div class="proof-columns">
      <div class="proof before">
        <h3 class="proof-title">Antes fallaba</h3>
        {#each checks as check, index (index)}
          {@const lines = lastLines(check.outputTail)}
          <div class="proof-check">
            <code class="check-name">{check.name}</code>
            {#if lines.length > 0}
              <pre class="output-lines">{lines.join('\n')}</pre>
            {:else}
              <p class="hint">Sin salida.</p>
            {/if}
            {#if (check.outputTail ?? '').trim() !== ''}
              <details class="full-output">
                <summary>Ver salida completa</summary>
                <pre class="full-output-text">{check.outputTail}</pre>
              </details>
            {/if}
          </div>
        {/each}
      </div>

      <div class="proof after" class:failed={!allPass}>
        <h3 class="proof-title">{allPass ? 'Ahora pasa' : 'Ahora'}</h3>
        {#if !allPass}
          <p class="after-note">Alguna comprobación no pasa.</p>
        {/if}
        {#each checks as check, index (index)}
          {@const final = finalState(check.name)}
          <div class="proof-check">
            <code class="check-name">{check.name}</code>
            <p class="final-state">
              {#if final}
                {final.passed ? 'Correcta' : 'Fallida'}{#if final.timedOut}
                  (agotó el tiempo){/if}
              {:else}
                Sin resultado
              {/if}
            </p>
          </div>
        {/each}
      </div>
    </div>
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
    gap: 10px;
    min-width: 0;
  }

  h2,
  h3 {
    margin: 0;
  }

  h2,
  h3:not(.proof-title) {
    font-size: 14px;
    font-weight: 600;
  }

  .proof-columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
    min-width: 0;
  }

  .proof {
    min-width: 0;
    padding: 12px 14px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--hoja);
  }

  .proof-title {
    margin: 0 0 6px;
    font-size: 14px;
    font-weight: 650;
  }

  .before .proof-title {
    color: var(--ojo);
  }

  .after .proof-title {
    color: var(--bien);
  }

  .after.failed .proof-title {
    color: var(--ojo);
  }

  .after-note {
    margin: 0 0 6px;
    color: var(--ojo);
    font-size: 12.5px;
  }

  .proof-check {
    min-width: 0;
    margin-top: 8px;
  }

  .proof-check:first-of-type {
    margin-top: 0;
  }

  .check-name {
    display: block;
    min-width: 0;
    padding: 0;
    background: none;
    color: var(--tinta);
    font: 12px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
  }

  .output-lines,
  .full-output-text {
    margin: 2px 0 0;
    padding: 0;
    max-width: 100%;
    background: none;
    color: var(--tinta);
    font: 12px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .full-output {
    margin-top: 4px;
    min-width: 0;
  }

  .full-output summary {
    cursor: pointer;
    color: var(--tenue);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .full-output-text {
    margin-top: 4px;
    padding: 8px;
    border-radius: 6px;
    background: var(--cod);
  }

  .final-state {
    margin: 2px 0 0;
    overflow-wrap: anywhere;
  }

  .test-files-empty {
    margin: 0;
    border-color: var(--ojo);
    background: var(--ojo-f);
    color: var(--ojo);
  }

  .reproduction-changed {
    margin: 0;
  }

  @media (max-width: 560px) {
    .proof-columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
