<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    connectWorkItems,
    disconnectWorkItems,
    getWorkItem,
    searchWorkItems,
    toAppError,
    workItemsStatus,
    type ImportedWorkItem,
    type Project,
    type WorkItemProvider,
    type WorkItemsStatus,
    type WorkItemSummary,
  } from './api';
  import { WORK_ITEMS_TEXTS } from './workItems';

  type Props = {
    provider: WorkItemProvider;
    project: Project;
    currentDraft: string;
    onImport: (imported: ImportedWorkItem) => void;
    onStatusChange?: (status: WorkItemsStatus) => void;
    onClose: () => void;
  };

  let {
    provider,
    project,
    currentDraft,
    onImport,
    onStatusChange,
    onClose,
  }: Props = $props();

  const texts = $derived(WORK_ITEMS_TEXTS[provider]);

  let status = $state<WorkItemsStatus | null>(null);
  let loadingStatus = $state(true);
  let loadError = $state<string | null>(null);
  let changingConnection = $state(false);
  let busy = $state(false);
  let actionError = $state<string | null>(null);
  let fieldErrors = $state<Record<string, string>>({});
  let url = $state('');
  let email = $state('');
  let token = $state('');

  let query = $state('');
  let includeClosed = $state(false);
  let results = $state<WorkItemSummary[] | null>(null);
  let searching = $state(false);
  let searchError = $state<string | null>(null);

  let selectedId = $state<number | null>(null);
  let preview = $state<ImportedWorkItem | null>(null);
  let previewLoading = $state(false);
  let previewError = $state<string | null>(null);
  let confirmingReplace = $state(false);

  let destroyed = false;
  let currentProjectId = untrack(() => project.id);
  let currentProvider = untrack(() => provider);
  let statusSeq = 0;
  let searchSeq = 0;
  let previewSeq = 0;

  const connection = $derived(
    status?.configured && status.hasToken && !changingConnection
      ? status.configured
      : null,
  );

  const canKeepToken = $derived(
    !!status?.hasToken &&
      (provider === 'azuredevops' ||
        (url.trim() === (status?.configured?.webUrl ?? '') &&
          email.trim() === (status?.configured?.email ?? ''))),
  );

  function resetState() {
    statusSeq += 1;
    searchSeq += 1;
    previewSeq += 1;
    status = null;
    loadingStatus = true;
    loadError = null;
    changingConnection = false;
    busy = false;
    actionError = null;
    fieldErrors = {};
    url = '';
    email = '';
    token = '';
    query = '';
    includeClosed = false;
    results = null;
    searching = false;
    searchError = null;
    selectedId = null;
    preview = null;
    previewLoading = false;
    previewError = null;
    confirmingReplace = false;
  }

  function applyStatus(next: WorkItemsStatus) {
    status = next;
    url = next.configured?.webUrl ?? next.suggestedUrl ?? '';
    email = next.configured?.email ?? '';
    token = '';
    fieldErrors = {};
    actionError = null;
    loadError = null;
  }

  function clearResults() {
    searchSeq += 1;
    previewSeq += 1;
    results = null;
    searching = false;
    searchError = null;
    selectedId = null;
    preview = null;
    previewLoading = false;
    previewError = null;
    confirmingReplace = false;
  }

  async function loadStatus() {
    const seq = ++statusSeq;
    const projectId = project.id;
    const requestProvider = provider;
    loadingStatus = true;
    loadError = null;
    try {
      const next = await workItemsStatus(projectId, requestProvider);
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      applyStatus(next);
      if (next.configured && next.hasToken) {
        changingConnection = false;
        void runSearch('', false);
      } else {
        changingConnection = false;
      }
    } catch (error) {
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      loadError = toAppError(error).message;
    } finally {
      if (
        !destroyed &&
        seq === statusSeq &&
        projectId === project.id &&
        requestProvider === provider
      ) {
        loadingStatus = false;
      }
    }
  }

  onMount(() => {
    destroyed = false;
    void loadStatus();
  });

  onDestroy(() => {
    destroyed = true;
    statusSeq += 1;
    searchSeq += 1;
    previewSeq += 1;
  });

  $effect(() => {
    const incoming = project.id;
    const incomingProvider = provider;
    untrack(() => {
      if (incoming === currentProjectId && incomingProvider === currentProvider) {
        return;
      }
      currentProjectId = incoming;
      currentProvider = incomingProvider;
      resetState();
      void loadStatus();
    });
  });

  async function focusFirstError(errors: Record<string, string>) {
    await tick();
    if ('url' in errors) document.getElementById('work-items-url')?.focus();
    else if (texts.showEmail && 'email' in errors)
      document.getElementById('work-items-email')?.focus();
    else if ('token' in errors) document.getElementById('work-items-token')?.focus();
  }

  async function connect() {
    if (busy) return;
    busy = true;
    actionError = null;
    fieldErrors = {};
    const projectId = project.id;
    const requestProvider = provider;
    const seq = ++statusSeq;
    try {
      const trimmedToken = token.trim();
      const next = await connectWorkItems(projectId, requestProvider, {
        url: url.trim(),
        email:
          requestProvider === 'azuredevops' ? null : email.trim(),
        token: trimmedToken === '' ? null : trimmedToken,
      });
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      applyStatus(next);
      changingConnection = false;
      onStatusChange?.(next);
      if (next.configured && next.hasToken) {
        void runSearch('', false);
      }
    } catch (error) {
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      const appError = toAppError(error);
      actionError = appError.message;
      fieldErrors = appError.fields ?? {};
      await focusFirstError(fieldErrors);
    } finally {
      if (
        !destroyed &&
        seq === statusSeq &&
        projectId === project.id &&
        requestProvider === provider
      ) {
        busy = false;
      }
    }
  }

  async function disconnect() {
    if (busy) return;
    busy = true;
    actionError = null;
    fieldErrors = {};
    const projectId = project.id;
    const requestProvider = provider;
    const seq = ++statusSeq;
    try {
      const next = await disconnectWorkItems(projectId, requestProvider);
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      clearResults();
      changingConnection = false;
      applyStatus(next);
      onStatusChange?.(next);
      await tick();
      document.getElementById('work-items-url')?.focus();
    } catch (error) {
      if (
        destroyed ||
        seq !== statusSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      actionError = toAppError(error).message;
    } finally {
      if (
        !destroyed &&
        seq === statusSeq &&
        projectId === project.id &&
        requestProvider === provider
      ) {
        busy = false;
      }
    }
  }

  function cancelConnection() {
    actionError = null;
    fieldErrors = {};
    if (status?.configured && status.hasToken) {
      changingConnection = false;
      url = status.configured.webUrl;
      email = status.configured.email ?? '';
      token = '';
    } else {
      onClose();
    }
  }

  function changeConnection() {
    actionError = null;
    fieldErrors = {};
    url = status?.configured?.webUrl ?? status?.suggestedUrl ?? '';
    email = status?.configured?.email ?? '';
    token = '';
    changingConnection = true;
    void tick().then(() => {
      document.getElementById('work-items-url')?.focus();
    });
  }

  async function runSearch(nextQuery: string, nextClosed: boolean) {
    const seq = ++searchSeq;
    const projectId = project.id;
    const requestProvider = provider;
    query = nextQuery;
    includeClosed = nextClosed;
    searching = true;
    searchError = null;
    results = null;
    selectedId = null;
    preview = null;
    previewError = null;
    previewLoading = false;
    confirmingReplace = false;
    previewSeq += 1;
    try {
      const items = await searchWorkItems(
        projectId,
        requestProvider,
        nextQuery,
        nextClosed,
      );
      if (
        destroyed ||
        seq !== searchSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      results = items;
    } catch (error) {
      if (
        destroyed ||
        seq !== searchSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      results = [];
      searchError = toAppError(error).message;
    } finally {
      if (
        !destroyed &&
        seq === searchSeq &&
        projectId === project.id &&
        requestProvider === provider
      ) {
        searching = false;
      }
    }
  }

  function handleQueryKeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter') return;
    event.preventDefault();
    void runSearch(query, includeClosed);
  }

  async function openItem(item: WorkItemSummary) {
    const seq = ++previewSeq;
    const projectId = project.id;
    const requestProvider = provider;
    selectedId = item.id;
    preview = null;
    previewError = null;
    previewLoading = true;
    confirmingReplace = false;
    try {
      const imported = await getWorkItem(projectId, requestProvider, item.id);
      if (
        destroyed ||
        seq !== previewSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      preview = imported;
    } catch (error) {
      if (
        destroyed ||
        seq !== previewSeq ||
        projectId !== project.id ||
        requestProvider !== provider
      )
        return;
      previewError = toAppError(error).message;
    } finally {
      if (
        !destroyed &&
        seq === previewSeq &&
        projectId === project.id &&
        requestProvider === provider
      ) {
        previewLoading = false;
      }
    }
  }

  function useAsRequest() {
    if (!preview) return;
    const draft = currentDraft.trim();
    if (draft === '' || draft === preview.requestText.trim()) {
      onImport(preview);
    } else {
      confirmingReplace = true;
    }
  }

  function confirmReplace() {
    if (!preview) return;
    confirmingReplace = false;
    onImport(preview);
  }

  function attachmentNotice(count: number): string {
    return count === 1
      ? 'Incluye 1 adjunto; en la petición se cita su nombre sin descargarlo.'
      : `Incluye ${count} adjuntos; en la petición se citan sus nombres sin descargarlos.`;
  }
</script>

<section class="work-items-panel" aria-label={texts.panelLabel}>
  {#if loadingStatus}
    <p class="notice" role="status">{texts.loading}</p>
  {:else if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void loadStatus()}>Reintentar</button>
    </div>
  {:else if status}
    {#if connection}
      <div class="work-items-browser">
        <header class="work-items-browse-head">
          <p class="work-items-target">
            <strong>{connection.label}</strong>
          </p>
          <div class="work-items-actions">
            <button
              type="button"
              disabled={searching || busy}
              onclick={() => void runSearch(query, includeClosed)}
            >
              Actualizar
            </button>
            <button type="button" disabled={busy} onclick={changeConnection}>
              Cambiar conexión
            </button>
            <button
              type="button"
              disabled={busy}
              onclick={() => void disconnect()}
            >
              Desconectar
            </button>
          </div>
        </header>

        <div class="work-items-search" role="search">
          <div class="field work-items-query-field">
            <label for="work-items-query">{texts.searchLabel}</label>
            <input
              id="work-items-query"
              type="search"
              bind:value={query}
              placeholder={texts.searchPlaceholder}
              onkeydown={handleQueryKeydown}
            />
          </div>
          <label class="work-items-check">
            <input type="checkbox" bind:checked={includeClosed} />
            <span>Incluir cerradas</span>
          </label>
          <button
            type="button"
            class="primary"
            disabled={searching}
            onclick={() => void runSearch(query, includeClosed)}
          >
            Buscar
          </button>
        </div>

        {#if searchError}
          <p class="notice error" role="alert">{searchError}</p>
        {/if}

        {#if searching}
          <p class="notice" role="status">Buscando tareas…</p>
        {:else if results !== null}
          {#if results.length === 0}
            {#if !searchError}
              <p class="muted">No se encontraron tareas.</p>
            {/if}
          {:else}
            <ul class="work-items-results" aria-label={texts.resultsLabel}>
              {#each results as item (item.id)}
                <li>
                  <button
                    type="button"
                    class="work-items-result"
                    class:selected={selectedId === item.id}
                    aria-pressed={selectedId === item.id}
                    onclick={() => void openItem(item)}
                  >
                    <span class="result-top">
                      <span class="result-id">{item.key}</span>
                      <span class="result-type">{item.itemType}</span>
                      <span class="result-state">{item.state}</span>
                    </span>
                    <span class="result-title">{item.title}</span>
                    {#if item.assignedTo}
                      <span class="result-assigned">
                        Asignado a {item.assignedTo}
                      </span>
                    {/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}

        {#if previewLoading}
          <p class="notice" role="status">Cargando tarea…</p>
        {:else if previewError}
          <p class="notice error" role="alert">{previewError}</p>
        {:else if preview}
          <article class="work-items-preview" aria-label="Vista previa de la tarea">
            <p class="preview-meta">
              {preview.item.key} · {preview.item.itemType} · {preview.item.state}
            </p>
            <h3>{preview.item.title}</h3>
            {#if preview.item.assignedTo}
              <p class="muted">Asignado a {preview.item.assignedTo}</p>
            {/if}
            {#if preview.item.description}
              <p class="preview-text">{preview.item.description}</p>
            {/if}
            {#if preview.item.reproSteps}
              <h4>Pasos para reproducir</h4>
              <p class="preview-text">{preview.item.reproSteps}</p>
            {/if}
            {#if preview.item.acceptanceCriteria}
              <h4>Criterios de aceptación</h4>
              <p class="preview-text">{preview.item.acceptanceCriteria}</p>
            {/if}
            {#if preview.item.tags.length > 0}
              <p class="muted">Etiquetas: {preview.item.tags.join(', ')}</p>
            {/if}
            {#if preview.item.links.length > 0}
              <h4>Enlaces relacionados</h4>
              <ul class="preview-links">
                {#each preview.item.links as link, index (index)}
                  <li>
                    {#if link.label}<span>{link.label}: </span>{/if}
                    <span class="preview-url">{link.url}</span>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if preview.item.attachments.length > 0}
              <p class="notice warning">
                {attachmentNotice(preview.item.attachments.length)}
              </p>
              <ul class="preview-links">
                {#each preview.item.attachments as attachment, index (index)}
                  <li>{attachment.name}</li>
                {/each}
              </ul>
            {/if}
            <div class="work-items-actions">
              <button type="button" class="primary" onclick={useAsRequest}>
                Usar como petición
              </button>
            </div>
            {#if confirmingReplace}
              <div
                class="replace-confirm"
                role="group"
                aria-label="Confirmar sustitución de la petición"
              >
                <p>Ya tienes texto escrito en la petición.</p>
                <div class="work-items-actions">
                  <button type="button" class="primary" onclick={confirmReplace}>
                    Sustituir petición
                  </button>
                  <button
                    type="button"
                    onclick={() => {
                      confirmingReplace = false;
                    }}
                  >
                    Cancelar
                  </button>
                </div>
              </div>
            {/if}
          </article>
        {/if}
      </div>
    {:else}
      <div class="work-items-connect">
        <p class="hint">{texts.hint}</p>
        <div class="field">
          <label for="work-items-url">{texts.urlLabel}</label>
          <input
            id="work-items-url"
            type="text"
            bind:value={url}
            onkeydown={(event) => {
              if (event.key === 'Enter') event.preventDefault();
            }}
            aria-invalid={fieldErrors.url ? 'true' : undefined}
            aria-describedby={fieldErrors.url
              ? 'work-items-url-help work-items-url-error'
              : 'work-items-url-help'}
          />
          <p id="work-items-url-help" class="hint">{texts.urlHelp}</p>
          {#if fieldErrors.url}
            <p id="work-items-url-error" class="field-error">
              {fieldErrors.url}
            </p>
          {/if}
        </div>
        {#if texts.showEmail}
          <div class="field">
            <label for="work-items-email">{texts.emailLabel}</label>
            <input
              id="work-items-email"
              type="email"
              bind:value={email}
              onkeydown={(event) => {
                if (event.key === 'Enter') event.preventDefault();
              }}
              aria-invalid={fieldErrors.email ? 'true' : undefined}
              aria-describedby={fieldErrors.email
                ? 'work-items-email-error'
                : undefined}
            />
            {#if fieldErrors.email}
              <p id="work-items-email-error" class="field-error">
                {fieldErrors.email}
              </p>
            {/if}
          </div>
        {/if}
        <div class="field">
          <label for="work-items-token">{texts.tokenLabel}</label>
          <input
            id="work-items-token"
            type="password"
            autocomplete="off"
            bind:value={token}
            onkeydown={(event) => {
              if (event.key === 'Enter') event.preventDefault();
            }}
            aria-invalid={fieldErrors.token ? 'true' : undefined}
            aria-describedby="work-items-token-help{canKeepToken
              ? ' work-items-token-saved'
              : ''}{fieldErrors.token ? ' work-items-token-error' : ''}"
          />
          <p id="work-items-token-help" class="hint">{texts.tokenHelp}</p>
          {#if canKeepToken}
            <p id="work-items-token-saved" class="hint">
              Déjalo vacío para conservar el token actual.
            </p>
          {/if}
          {#if fieldErrors.token}
            <p id="work-items-token-error" class="field-error">
              {fieldErrors.token}
            </p>
          {/if}
        </div>
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}
        <div class="work-items-actions">
          <button
            type="button"
            class="primary"
            disabled={busy}
            onclick={() => void connect()}
          >
            Conectar
          </button>
          {#if status.configured}
            <button
              type="button"
              disabled={busy}
              onclick={() => void disconnect()}
            >
              Desconectar
            </button>
          {/if}
          <button type="button" disabled={busy} onclick={cancelConnection}>
            Cancelar
          </button>
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .work-items-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    max-width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--lienzo);
    overflow-wrap: anywhere;
  }

  .work-items-panel p {
    margin: 0;
  }

  .work-items-browser,
  .work-items-connect {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .work-items-browse-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .work-items-target {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .work-items-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
  }

  .work-items-search {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px 10px;
    min-width: 0;
  }

  .work-items-query-field {
    flex: 1 1 14rem;
    min-width: 0;
    max-width: 100%;
  }

  .work-items-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    min-width: 0;
    font-size: 13px;
    cursor: pointer;
  }

  .work-items-check input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
  }

  .work-items-results {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .work-items-results li {
    min-width: 0;
  }

  .work-items-result {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: 100%;
    min-width: 0;
    padding: 8px 10px;
    text-align: left;
    font-weight: 400;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .work-items-result.selected {
    border-color: var(--tinta);
  }

  .result-top {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
    min-width: 0;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .result-id,
  .result-type {
    font-weight: 600;
  }

  .result-title {
    display: block;
    min-width: 0;
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .result-assigned {
    min-width: 0;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .work-items-preview {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--hoja);
  }

  .work-items-preview h3,
  .work-items-preview h4 {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .work-items-preview h3 {
    font-size: 15px;
  }

  .work-items-preview h4 {
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .preview-meta {
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .preview-text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .preview-links {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    margin: 0;
    padding-left: 1.25rem;
  }

  .preview-links li,
  .preview-url {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .preview-url {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .replace-confirm {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding-top: 8px;
    border-top: 1px solid var(--linea);
  }

  .work-items-panel :global(.notice) {
    margin: 0;
    font-size: 13px;
  }

  @media (max-width: 560px) {
    .work-items-panel {
      padding: 8px 10px;
    }
  }
</style>
