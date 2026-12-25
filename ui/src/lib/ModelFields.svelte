<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import {
    CLI_NAMES,
    type ExecCli,
    type ModelChoice,
    type ModelOption,
    type ModelsProblem,
  } from './api';
  import { effortLabel, normalizeEffort } from './effort';
  import { loadModels, modelsState, reloadModels } from './models.svelte';

  type RoleName = 'redactar' | 'revisar' | 'implementar' | 'refuerzo';

  type Props = {
    role: RoleName;
    choice: ModelChoice;
    error?: string;
    errorId?: string;
    cliId: string;
    modelId: string;
    effortId?: string;
    hideLabels?: boolean;
    disabled?: boolean;
    onChange: (choice: ModelChoice) => void;
  };

  let {
    role,
    choice,
    error,
    errorId,
    cliId,
    modelId,
    effortId,
    hideLabels = false,
    disabled = false,
    onChange,
  }: Props = $props();

  const CLI_OPTIONS = Object.entries(CLI_NAMES) as Array<[ExecCli, string]>;

  type Remembered = { model: string; effort: string | null };

  const initialChoice = untrack(() => ({
    cli: choice.cli,
    model: choice.model,
    effort: normalizeEffort(choice.effort),
  }));
  const initialRemembered = (): Record<ExecCli, Remembered> => ({
    claude: { model: '', effort: null },
    codex: { model: '', effort: null },
    copilot: { model: '', effort: null },
    opencode: { model: '', effort: null },
    [initialChoice.cli]: {
      model: initialChoice.model,
      effort: initialChoice.effort,
    },
  });
  let remembered = $state<Record<ExecCli, Remembered>>(initialRemembered());

  let modelSelect = $state<HTMLSelectElement>();
  let effortSelect = $state<HTMLSelectElement>();
  let effortNotice = $state<string | null>(null);

  const resolvedEffortId = $derived(effortId ?? `${modelId}-effort`);

  onMount(() => {
    void loadModels();
  });

  const entry = $derived(
    modelsState.clis.find((item) => item.cli === choice.cli),
  );
  const options = $derived(entry?.models ?? []);
  const hasModels = $derived(options.length > 0);
  const showRetry = $derived(
    !hasModels &&
      (entry?.problem !== null && entry?.problem !== undefined
        ? true
        : entry === undefined && modelsState.commandFailed),
  );
  const reason = $derived(
    problemReason(
      choice.cli,
      entry?.problem ?? ('failed' satisfies ModelsProblem),
    ),
  );

  function problemReason(cli: ExecCli, problem: ModelsProblem): string {
    const name = CLI_NAMES[cli];
    if (problem === 'notInstalled') return `${name} no está instalado.`;
    if (problem === 'timeout') return `${name} ha tardado demasiado en responder.`;
    return `No se han podido detectar los modelos de ${name}.`;
  }

  function opencodeParts(model: ModelOption): {
    provider: string;
    name: string;
  } {
    const slash = model.id.indexOf('/');
    if (slash < 0) return { provider: model.id, name: model.id };
    return {
      provider: model.id.slice(0, slash),
      name: model.id.slice(slash + 1),
    };
  }

  function baseLabel(cli: ExecCli, model: ModelOption): string {
    if (cli === 'opencode') return opencodeParts(model).name;
    return model.name || model.id;
  }

  const labeled = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const model of options) {
      const label = baseLabel(choice.cli, model);
      counts.set(label, (counts.get(label) ?? 0) + 1);
    }
    return options.map((model) => {
      const label = baseLabel(choice.cli, model);
      return {
        id: model.id,
        label:
          (counts.get(label) ?? 0) > 1 ? `${label} (${model.id})` : label,
      };
    });
  });

  const optionSignature = $derived(
    labeled.map((option) => option.id).join('\u0000'),
  );

  const opencodeGroups = $derived.by(() => {
    const groups: Array<{
      provider: string;
      options: Array<{ id: string; label: string }>;
    }> = [];
    for (const model of options) {
      const { provider } = opencodeParts(model);
      const display = labeled.find((item) => item.id === model.id);
      if (!display) continue;
      let group = groups.find((item) => item.provider === provider);
      if (!group) {
        group = { provider, options: [] };
        groups.push(group);
      }
      group.options.push(display);
    }
    return groups;
  });

  const modelMissing = $derived(
    choice.model !== '' && !options.some((model) => model.id === choice.model),
  );

  const selectedModel = $derived(
    options.find((model) => model.id === choice.model),
  );
  const modelEfforts = $derived<string[] | null>(
    selectedModel?.efforts ?? null,
  );
  const defaultEffort = $derived<string | null>(
    selectedModel?.defaultEffort ?? null,
  );
  const currentEffort = $derived(normalizeEffort(choice.effort));
  const showEffort = $derived(
    (modelEfforts !== null && modelEfforts.length > 0) ||
      currentEffort !== null,
  );

  const effortOptions = $derived.by(() => {
    const items: Array<{ value: string; label: string }> = [
      {
        value: '',
        label:
          defaultEffort === null
            ? 'El del modelo'
            : `El del modelo (${effortLabel(defaultEffort).toLowerCase()})`,
      },
    ];
    const known = modelEfforts ?? [];
    for (const id of known) {
      items.push({ value: id, label: effortLabel(id) });
    }
    if (currentEffort !== null && !known.includes(currentEffort)) {
      const suffix = modelEfforts === null ? '' : ' (no disponible)';
      items.push({
        value: currentEffort,
        label: `${effortLabel(currentEffort)}${suffix}`,
      });
    }
    return items;
  });

  const effortOptionSignature = $derived(
    effortOptions
      .map((option) => `${option.value}\u0000${option.label}`)
      .join('\u0001'),
  );

  function choiceFor(
    cli: ExecCli,
    model: string,
    effort: string | null,
  ): ModelChoice {
    return effort === null ? { cli, model } : { cli, model, effort };
  }

  /** Sin etiqueta a la vista, un nivel suelto no dice de qué es. */
  function visibleEffort(label: string): string {
    if (!hideLabels) return label;
    return `Esfuerzo: ${label.charAt(0).toLowerCase()}${label.slice(1)}`;
  }

  function modelLabel(id: string): string {
    return labeled.find((item) => item.id === id)?.label ?? id;
  }

  $effect(() => {
    void choice.cli;
    void hasModels;
    void optionSignature;
    const desired = choice.model;
    if (!modelSelect || !hasModels) return;
    modelSelect.value = desired;
    if (modelSelect.value !== desired) {
      const index = Array.from(modelSelect.options).findIndex(
        (option) => option.value === desired,
      );
      if (index >= 0) modelSelect.selectedIndex = index;
    }
  });

  $effect(() => {
    void choice.cli;
    void choice.model;
    void currentEffort;
    void showEffort;
    void effortOptionSignature;
    const desired = currentEffort ?? '';
    if (!effortSelect || !showEffort) return;
    effortSelect.value = desired;
    if (effortSelect.value !== desired) {
      const index = Array.from(effortSelect.options).findIndex(
        (option) => option.value === desired,
      );
      if (index >= 0) effortSelect.selectedIndex = index;
    }
  });

  function updateModel(value: string) {
    const cli = choice.cli;
    const current = normalizeEffort(choice.effort);
    const target = options.find((model) => model.id === value);
    const known = target?.efforts ?? null;
    let nextEffort = current;
    let notice: string | null = null;
    if (current !== null) {
      if (known !== null && known.includes(current)) {
        nextEffort = current;
      } else {
        nextEffort = null;
        const label = modelLabel(value) || value;
        const effort = effortLabel(current);
        notice =
          known === null
            ? `No se sabe si ${label} admite el esfuerzo «${effort}»: se usará el del modelo.`
            : `${label} no admite el esfuerzo «${effort}»: se usará el del modelo.`;
      }
    }
    remembered[cli] = { model: value, effort: nextEffort };
    effortNotice = notice;
    onChange(choiceFor(cli, value, nextEffort));
  }

  function handleCliChange(event: Event) {
    const cli = (event.currentTarget as HTMLSelectElement).value as ExecCli;
    if (cli === choice.cli) return;
    const previous = remembered[cli] ?? { model: '', effort: null };
    effortNotice = null;
    onChange(choiceFor(cli, previous.model, previous.effort));
  }

  function handleModelSelect(event: Event) {
    updateModel((event.currentTarget as HTMLSelectElement).value);
  }

  function handleModelInput(event: Event) {
    updateModel((event.currentTarget as HTMLInputElement).value);
  }

  function handleEffortChange(event: Event) {
    const effort = normalizeEffort(
      (event.currentTarget as HTMLSelectElement).value,
    );
    remembered[choice.cli] = { model: choice.model, effort };
    effortNotice = null;
    onChange(choiceFor(choice.cli, choice.model, effort));
  }
</script>

<div class="model-fields">
  <div class="field">
    <label class={hideLabels ? 'visually-hidden' : undefined} for={cliId}>
      CLI para {role}
    </label>
    <select
      id={cliId}
      value={choice.cli}
      disabled={disabled}
      onchange={handleCliChange}
    >
      {#each CLI_OPTIONS as [value, name] (value)}
        <option {value}>{name}</option>
      {/each}
    </select>
  </div>

  <div class="field">
    <label class={hideLabels ? 'visually-hidden' : undefined} for={modelId}>
      Modelo para {role}
    </label>

    {#if hasModels}
      <select
        id={modelId}
        bind:this={modelSelect}
        value={choice.model}
        disabled={disabled}
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={error && errorId ? errorId : undefined}
        onchange={handleModelSelect}
      >
        {#if choice.model === ''}
          <option value="">Elige un modelo</option>
        {:else if modelMissing}
          <option value={choice.model}>{choice.model} (no disponible)</option>
        {/if}
        {#if choice.cli === 'opencode'}
          {#each opencodeGroups as group (group.provider)}
            <optgroup label={group.provider}>
              {#each group.options as option (option.id)}
                <option value={option.id}>{option.label}</option>
              {/each}
            </optgroup>
          {/each}
        {:else}
          {#each labeled as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        {/if}
      </select>
    {:else if showRetry}
      <input
        id={modelId}
        type="text"
        value={choice.model}
        disabled={disabled}
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={error && errorId ? errorId : undefined}
        oninput={handleModelInput}
      />
      <p class="hint">{reason}</p>
      <button
        type="button"
        class="retry-button"
        disabled={disabled || modelsState.loading}
        onclick={() => void reloadModels()}
      >
        {modelsState.loading ? 'Buscando…' : 'Volver a buscar'}
      </button>
    {:else}
      <select
        id={modelId}
        value={choice.model}
        disabled={disabled}
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={error && errorId ? errorId : undefined}
      >
        {#if choice.model === ''}
          <option value="">Elige un modelo</option>
        {:else}
          <option value={choice.model}>{choice.model}</option>
        {/if}
      </select>
      <p class="hint" role="status">Buscando modelos…</p>
    {/if}

    {#if error}
      <p id={errorId} class="field-error">{error}</p>
    {/if}
  </div>

  {#if showEffort}
    <div class="field effort-field">
      <label
        class={hideLabels ? 'visually-hidden' : undefined}
        for={resolvedEffortId}
      >
        Esfuerzo para {role}
      </label>
      <select
        id={resolvedEffortId}
        bind:this={effortSelect}
        value={currentEffort ?? ''}
        disabled={disabled}
        onchange={handleEffortChange}
      >
        {#each effortOptions as option (option.value)}
          <option value={option.value}>{visibleEffort(option.label)}</option>
        {/each}
      </select>
    </div>
  {/if}

  {#if effortNotice}
    <p class="hint effort-notice" role="status">{effortNotice}</p>
  {/if}
</div>

<style>
  .model-fields {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) minmax(0, 1.9fr);
    align-items: start;
    gap: 10px;
    min-width: 0;
  }

  .model-fields > .field {
    min-width: 0;
  }

  .field .hint {
    margin: 0;
  }

  .effort-notice {
    grid-column: 1 / -1;
    margin: 0;
  }

  .retry-button {
    align-self: flex-start;
  }

  @media (max-width: 759.98px) {
    .model-fields {
      grid-template-columns: minmax(0, 1fr) minmax(0, 2.4fr);
    }

    .effort-field {
      grid-column: 1 / -1;
    }
  }
</style>
