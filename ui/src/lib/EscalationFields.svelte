<script lang="ts">
  import type { ExecCli, ModelChoice } from './api';
  import ModelFields from './ModelFields.svelte';

  type Props = {
    choice: ModelChoice | null | undefined;
    implementerCli: ExecCli;
    idPrefix: string;
    error?: string;
    errorId: string;
    hideLabels?: boolean;
    disabled?: boolean;
    onChange: (choice: ModelChoice | null) => void;
  };

  let {
    choice,
    implementerCli,
    idPrefix,
    error,
    errorId,
    hideLabels = false,
    disabled = false,
    onChange,
  }: Props = $props();
</script>

<div class="escalation">
  <label class="check-label">
    <input
      type="checkbox"
      checked={!!choice}
      {disabled}
      aria-describedby={`${idPrefix}-escalation-hint`}
      onchange={(event) =>
        onChange(
          event.currentTarget.checked
            ? { cli: implementerCli, model: '' }
            : null,
        )}
    />
    <span>Usar un modelo de refuerzo</span>
  </label>
  <p id={`${idPrefix}-escalation-hint`} class="hint">
    Si una tarea falla dos veces, este modelo lo intenta una vez más. Conviene
    que sea más potente.
  </p>
  {#if choice}
    <fieldset class="escalation-group">
      <legend>Refuerzo</legend>
      <ModelFields
        role="refuerzo"
        {choice}
        {error}
        {errorId}
        cliId={`${idPrefix}-cli-escalation`}
        modelId={`${idPrefix}-model-escalation`}
        effortId={`${idPrefix}-effort-escalation`}
        {hideLabels}
        {disabled}
        {onChange}
      />
    </fieldset>
  {/if}
</div>

<style>
  .escalation {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .check-label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .check-label input {
    flex: none;
    width: auto;
  }

  .hint {
    margin: 0;
  }

  .escalation-group {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .escalation-group > legend {
    margin-bottom: 4px;
    padding: 0;
    font-weight: 600;
  }
</style>
