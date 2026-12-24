<script lang="ts">
  import type { Run } from './api';

  type Props = {
    run: Run;
    onOpenProjectSettings?: () => void;
  };

  let { run, onOpenProjectSettings }: Props = $props();

  const help = $derived(run.help);
  const failedPreparing = $derived(
    help?.resumePhase?.name === 'preparing',
  );
</script>

<section class="help-summary" aria-label="Ayuda">
  {#if help}
    <h2 class="help-reason">{help.reason}</h2>
    <pre class="help-detail">{help.detail}</pre>
  {:else}
    <p class="notice warning">
      La ejecución necesita ayuda, pero no tiene detalle guardado.
    </p>
  {/if}

  {#if failedPreparing}
    <div class="notice preparing-note">
      <p>Se usará la configuración actual del proyecto</p>
      <button
        type="button"
        onclick={() => onOpenProjectSettings?.()}
      >
        Abrir configuración del proyecto
      </button>
    </div>
  {/if}
</section>

<style>
  .help-summary {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .help-reason {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .help-detail {
    max-width: 100%;
    margin: 0;
    padding: 12px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .preparing-note {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    border-color: var(--ojo);
    background: var(--ojo-f);
    color: var(--ojo);
  }

  .preparing-note p {
    margin: 0;
  }
</style>
