<script lang="ts">
  import type { CheckResult } from './api';
  import { duration } from './format';

  type Props = {
    checks: CheckResult[];
    source: 'baseline' | 'result';
    pending?: boolean;
    waiting?: boolean;
    onOpenProjectSettings?: () => void;
  };

  let {
    checks,
    source,
    pending = false,
    waiting = false,
    onOpenProjectSettings,
  }: Props = $props();

  const failing = $derived(checks.filter((check) => !check.passed));
</script>

<section class="checks-list">
  <h2>{source === 'baseline' ? 'Al empezar' : 'Con el cambio'}</h2>

  {#if checks.length === 0}
    {#if pending}
      <p class="muted">
        {waiting
          ? 'Se comprobarán al continuar.'
          : 'Se están comprobando mientras se prepara la propuesta.'}
      </p>
    {:else}
      <p class="muted">Sin comprobaciones.</p>
    {/if}
  {:else}
    <ul class="checks">
      {#each checks as check, index (index)}
        <li class="check" class:failed={!check.passed}>
          <div class="check-head">
            <strong class="check-name">{check.name}</strong>
            <span class="check-state">
              {check.passed ? 'Correcta' : 'Fallida'}
            </span>
            <span class="check-duration">{duration(check.durationMs)}</span>
            {#if check.failedBefore}
              <span class="failed-before">Ya fallaba antes de la ejecución</span>
            {/if}
            {#if check.timedOut}
              <span class="timed-out">Agotó el tiempo</span>
            {/if}
          </div>
          {#if !check.passed}
            <details class="output-details">
              <summary>Ver salida</summary>
              {#if (check.outputTail ?? '').trim() !== ''}
                <pre class="check-output">{check.outputTail}</pre>
              {:else}
                <p class="hint">Sin salida.</p>
              {/if}
            </details>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if source === 'baseline' && failing.length > 0}
    <p class="baseline-note">
      Las que ya fallaban no detectarán errores nuevos. Si su comando está mal,
      corrígelo en la configuración, descarta esta ejecución y pídelo de nuevo.
    </p>
    <button
      type="button"
      class="config-button"
      onclick={() => onOpenProjectSettings?.()}
    >
      Abrir configuración del proyecto
    </button>
  {/if}
</section>

<style>
  .baseline-note {
    margin: 0;
    max-width: 62ch;
    color: var(--tenue);
  }

  .checks-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  .checks {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .check {
    min-width: 0;
    padding: 10px 0;
    border-top: 1px solid var(--linea);
  }

  .check:first-child {
    padding-top: 0;
    border-top: 0;
  }

  .check-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
  }

  .check-name {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .check-state {
    color: var(--bien);
    font-weight: 600;
  }

  .check.failed .check-state {
    color: var(--ojo);
  }

  .check-duration,
  .timed-out {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .failed-before {
    color: var(--ojo);
    font-weight: 600;
    font-size: 12.5px;
  }

  .output-details {
    min-width: 0;
    margin-top: 6px;
  }

  summary {
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .check-output {
    max-width: 100%;
    margin: 6px 0 0;
    padding: 10px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .config-button {
    align-self: flex-start;
  }
</style>
