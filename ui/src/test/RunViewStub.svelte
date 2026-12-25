<script lang="ts">
  type Props = {
    runId: string;
    projectName?: string;
    onRunChanged?: () => void;
    onOpenProjectSettings?: () => void;
    onRunStarted?: (runId: string) => void;
  };

  let {
    runId,
    projectName = '',
    onRunChanged,
    onOpenProjectSettings,
    onRunStarted,
  }: Props = $props();
</script>

<section class="run-view" aria-label="Ejecución de prueba">
  <h1>Ejecución</h1>
  <p>Ejecución {runId}</p>
  <p>Proyecto {projectName}</p>
  <button type="button" onclick={() => onRunChanged?.()}>
    Avisar cambio
  </button>
  <button type="button" onclick={() => onOpenProjectSettings?.()}>
    Abrir configuración del proyecto
  </button>
  <button type="button" onclick={() => onRunStarted?.('r-nueva')}>
    Empezar corrección
  </button>
</section>
