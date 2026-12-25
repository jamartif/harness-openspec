<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    azureDevopsStatus,
    disconnectAzureDevops,
    getAzureWorkItem,
    saveAzureDevops,
    searchAzureWorkItems,
    toAppError,
    type AzureDevOpsStatus,
    type ImportedWorkItem,
    type Project,
    type WorkItemSummary,
  } from './api';

  type Props = {
    project: Project;
    currentDraft: string;
    onImport: (imported: ImportedWorkItem) => void;
    onStatusChange?: (status: AzureDevOpsStatus) => void;
    onClose: () => void;
  };

  let {
    project,
    currentDraft,
    onImport,
    onStatusChange,
    onClose,
  }: Props = $props();

  let status = $state<AzureDevOpsStatus | null>(null);
  let loadingStatus = $state(true);
  let loadError = $state<string | null>(null);
  let changingConnection = $state(false);
  let busy = $state(false);
  let actionError = $state<string | null>(null);
  let fieldErrors = $state<Record<string, string>>({});
  let url = $state('');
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
  let statusSeq = 0;
  let searchSeq = 0;
  let previewSeq = 0;

  const connection = $derived(
    status?.configured && status.hasToken && !changingConnection
      ? status.configured
      : null,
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

  function applyStatus(next: AzureDevOpsStatus) {
    status = next;
    url = next.configured?.webUrl ?? next.suggestedUrl ?? '';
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
    loadingStatus = true;
    loadError = null;
    try {
      const next = await azureDevopsStatus(projectId);
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      applyStatus(next);
      if (next.configured && next.hasToken) {
        changingConnection = false;
        void runSearch('', false);
      } else {
        changingConnection = false;
      }
    } catch (error) {
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      loadError = toAppError(error).message;
    } finally {
      if (!destroyed && seq === statusSeq && projectId === project.id) {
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
    untrack(() => {
      if (incoming === currentProjectId) return;
      currentProjectId = incoming;
      resetState();
      void loadStatus();
    });
  });

  async function focusFirstError(errors: Record<string, string>) {
    await tick();
    if ('url' in errors) document.getElementById('azure-url')?.focus();
    else if ('token' in errors) document.getElementById('azure-token')?.focus();
  }

  async function connect() {
    if (busy) return;
    busy = true;
    actionError = null;
    fieldErrors = {};
    const projectId = project.id;
    const seq = ++statusSeq;
    try {
      const trimmedToken = token.trim();
      const next = await saveAzureDevops(
        projectId,
        url.trim(),
        trimmedToken === '' ? null : trimmedToken,
      );
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      applyStatus(next);
      changingConnection = false;
      onStatusChange?.(next);
      if (next.configured && next.hasToken) {
        void runSearch('', false);
      }
    } catch (error) {
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      const appError = toAppError(error);
      actionError = appError.message;
      fieldErrors = appError.fields ?? {};
      await focusFirstError(fieldErrors);
    } finally {
      if (!destroyed && seq === statusSeq && projectId === project.id) {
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
    const seq = ++statusSeq;
    try {
      const next = await disconnectAzureDevops(projectId);
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      clearResults();
      changingConnection = false;
      applyStatus(next);
      onStatusChange?.(next);
      await tick();
      document.getElementById('azure-url')?.focus();
    } catch (error) {
      if (destroyed || seq !== statusSeq || projectId !== project.id) return;
      actionError = toAppError(error).message;
    } finally {
      if (!destroyed && seq === statusSeq && projectId === project.id) {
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
      token = '';
    } else {
      onClose();
    }
  }

  function changeConnection() {
    actionError = null;
    fieldErrors = {};
    url = status?.configured?.webUrl ?? status?.suggestedUrl ?? '';
    token = '';
    changingConnection = true;
    void tick().then(() => {
      document.getElementById('azure-url')?.focus();
    });
  }

  async function runSearch(nextQuery: string, nextClosed: boolean) {
    const seq = ++searchSeq;
    const projectId = project.id;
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
      const items = await searchAzureWorkItems(
        projectId,
        nextQuery,
        nextClosed,
      );
      if (destroyed || seq !== searchSeq || projectId !== project.id) return;
      results = items;
    } catch (error) {
      if (destroyed || seq !== searchSeq || projectId !== project.id) return;
      results = [];
      searchError = toAppError(error).message;
    } finally {
      if (!destroyed && seq === searchSeq && projectId === project.id) {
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
    selectedId = item.id;
    preview = null;
    previewError = null;
    previewLoading = true;
    confirmingReplace = false;
    try {
      const imported = await getAzureWorkItem(projectId, item.id);
      if (destroyed || seq !== previewSeq || projectId !== project.id) return;
      preview = imported;
    } catch (error) {
      if (destroyed || seq !== previewSeq || projectId !== project.id) return;
      previewError = toAppError(error).message;
    } finally {
      if (!destroyed && seq === previewSeq && projectId === project.id) {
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

<section class="azure-work-items" aria-label="Azure DevOps">
  {#if loadingStatus}
    <p class="notice" role="status">Leyendo la conexión de Azure DevOps…</p>
  {:else if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void loadStatus()}>Reintentar</button>
    </div>
  {:else if status}
    {#if connection}
      <div class="azure-browser">
        <header class="azure-browse-head">
          <p class="azure-target">
            <strong>{connection.organization} / {connection.project}</strong>
          </p>
          <div class="azure-actions">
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

        <div class="azure-search" role="search">
          <div class="field azure-query-field">
            <label for="azure-query">Buscar tarea o bug</label>
            <input
              id="azure-query"
              type="search"
              bind:value={query}
              placeholder="Número (#123), texto del título o enlace"
              onkeydown={handleQueryKeydown}
            />
          </div>
          <label class="azure-check">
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
            <ul class="azure-results" aria-label="Tareas de Azure DevOps">
              {#each results as item (item.id)}
                <li>
                  <button
                    type="button"
                    class="azure-result"
                    class:selected={selectedId === item.id}
                    aria-pressed={selectedId === item.id}
                    onclick={() => void openItem(item)}
                  >
                    <span class="result-top">
                      <span class="result-id">#{item.id}</span>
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
          <article class="azure-preview" aria-label="Vista previa de la tarea">
            <p class="preview-meta">
              #{preview.item.id} · {preview.item.itemType} · {preview.item.state}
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
            <div class="azure-actions">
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
                <div class="azure-actions">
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
      <div class="azure-connect">
        <p class="hint">
          Conecta este proyecto a Azure DevOps en modo de solo lectura.
        </p>
        <div class="field">
          <label for="azure-url">Dirección del proyecto</label>
          <input
            id="azure-url"
            type="text"
            bind:value={url}
            onkeydown={(event) => {
              if (event.key === 'Enter') event.preventDefault();
            }}
            aria-invalid={fieldErrors.url ? 'true' : undefined}
            aria-describedby={fieldErrors.url
              ? 'azure-url-help azure-url-error'
              : 'azure-url-help'}
          />
          <p id="azure-url-help" class="hint">
            Por ejemplo, https://dev.azure.com/organizacion/proyecto
          </p>
          {#if fieldErrors.url}
            <p id="azure-url-error" class="field-error">{fieldErrors.url}</p>
          {/if}
        </div>
        <div class="field">
          <label for="azure-token">Token de acceso personal</label>
          <input
            id="azure-token"
            type="password"
            autocomplete="off"
            bind:value={token}
            onkeydown={(event) => {
              if (event.key === 'Enter') event.preventDefault();
            }}
            aria-invalid={fieldErrors.token ? 'true' : undefined}
            aria-describedby="azure-token-help{status.hasToken
              ? ' azure-token-saved'
              : ''}{fieldErrors.token ? ' azure-token-error' : ''}"
          />
          <p id="azure-token-help" class="hint">
            Solo lectura («Work Items: Read»). Se guarda en el llavero de macOS
            y nunca llega a los agentes.
          </p>
          {#if status.hasToken}
            <p id="azure-token-saved" class="hint">
              Déjalo vacío para conservar el token actual.
            </p>
          {/if}
          {#if fieldErrors.token}
            <p id="azure-token-error" class="field-error">
              {fieldErrors.token}
            </p>
          {/if}
        </div>
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}
        <div class="azure-actions">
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
  .azure-work-items {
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

  .azure-work-items p {
    margin: 0;
  }

  .azure-browser,
  .azure-connect {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .azure-browse-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .azure-target {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .azure-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
  }

  .azure-search {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px 10px;
    min-width: 0;
  }

  .azure-query-field {
    flex: 1 1 14rem;
    min-width: 0;
    max-width: 100%;
  }

  .azure-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    min-width: 0;
    font-size: 13px;
    cursor: pointer;
  }

  .azure-check input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
  }

  .azure-results {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .azure-results li {
    min-width: 0;
  }

  .azure-result {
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

  .azure-result.selected {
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

  .azure-preview {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--hoja);
  }

  .azure-preview h3,
  .azure-preview h4 {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .azure-preview h3 {
    font-size: 15px;
  }

  .azure-preview h4 {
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

  .azure-work-items :global(.notice) {
    margin: 0;
    font-size: 13px;
  }

  @media (max-width: 560px) {
    .azure-work-items {
      padding: 8px 10px;
    }
  }
</style>
