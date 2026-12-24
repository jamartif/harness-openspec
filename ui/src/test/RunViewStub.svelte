<script lang="ts">
  type Props = {
    runId: string;
    projectName?: string;
    onRunChanged?: () => void;
    onBack?: () => void;
    onOpenProjectSettings?: () => void;
  };

  let {
    runId,
    projectName = '',
    onRunChanged,
    onBack,
    onOpenProjectSettings,
  }: Props = $props();
</script>

<section class="run-view" aria-label="Ejecución de prueba">
  <h1>Ejecución</h1>
  <p>Ejecución {runId}</p>
  <p>Proyecto {projectName}</p>
  <button type="button" onclick={() => onRunChanged?.()}>
    Avisar cambio
  </button>
  <button type="button" onclick={() => onBack?.()}>
    Volver al proyecto
  </button>
  <button type="button" onclick={() => onOpenProjectSettings?.()}>
    Abrir configuración del proyecto
  </button>
</section>
