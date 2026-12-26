<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    createProject,
    pickFolder,
    toAppError,
    type Project,
  } from './api';

  type Props = {
    onCreated: (project: Project) => void;
    onCancel: () => void;
  };

  let { onCreated, onCancel }: Props = $props();

  let name = $state('');
  let folder = $state('');
  let picking = $state(false);
  let creating = $state(false);
  let error = $state<string | null>(null);
  let destroyed = false;

  onDestroy(() => {
    destroyed = true;
  });

  const trimmedName = $derived(name.trim());
  const targetPath = $derived.by(() => {
    if (folder === '' || trimmedName === '') return '';
    return folder.endsWith('/')
      ? `${folder}${trimmedName}`
      : `${folder}/${trimmedName}`;
  });
  const targetPathText = $derived(
    targetPath === '' ? '' : `Se creará ${targetPath}`,
  );
  const describedBy = $derived(
    error ? 'new-project-intro new-project-error' : 'new-project-intro',
  );
  const canCreate = $derived(
    !creating && !picking && folder !== '' && trimmedName !== '',
  );

  async function chooseFolder() {
    if (picking || creating) return;
    picking = true;
    error = null;
    try {
      const path = await pickFolder();
      if (destroyed || path === null) return;
      folder = path;
    } catch (cause) {
      if (!destroyed) error = toAppError(cause).message;
    } finally {
      if (!destroyed) picking = false;
    }
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (creating) return;
    if (folder === '' || trimmedName === '') return;
    creating = true;
    error = null;
    try {
      const project = await createProject(folder, trimmedName);
      if (destroyed) return;
      onCreated(project);
    } catch (cause) {
      if (!destroyed) error = toAppError(cause).message;
    } finally {
      if (!destroyed) creating = false;
    }
  }

  function cancel() {
    if (creating) return;
    onCancel();
  }
</script>

<section class="screen new-project" aria-labelledby="new-project-title">
  <h1 id="new-project-title" tabindex="-1">Crear proyecto</h1>
  <p id="new-project-intro" class="hint intro">
    La app crea la carpeta y un repositorio git con un primer commit. Después
    cuentas qué quieres construir.
  </p>

  <form class="new-project-form" onsubmit={handleSubmit} novalidate>
    {#if error}
      <p id="new-project-error" class="notice error" role="alert">{error}</p>
    {/if}

    <div class="field">
      <label for="new-project-name">Nombre</label>
      <input
        id="new-project-name"
        type="text"
        bind:value={name}
        disabled={creating}
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={describedBy}
      />
    </div>

    <div class="field">
      <label for="new-project-folder">Carpeta donde crearlo</label>
      <div class="folder-row">
        <input
          id="new-project-folder"
          type="text"
          readonly
          value={folder}
          disabled={creating}
          aria-invalid={error ? 'true' : undefined}
          aria-describedby={describedBy}
        />
        <button
          type="button"
          onclick={() => void chooseFolder()}
          disabled={picking || creating}
        >
          {picking ? 'Eligiendo…' : 'Elegir carpeta'}
        </button>
      </div>
    </div>

    {#if targetPathText}
      <p class="target-path" aria-live="polite">{targetPathText}</p>
    {/if}

    <div class="form-actions">
      <button
        type="submit"
        class="primary"
        disabled={!canCreate}
      >
        {creating ? 'Creando…' : 'Crear proyecto'}
      </button>
      <button type="button" onclick={cancel} disabled={creating}>
        Cancelar
      </button>
    </div>
  </form>
</section>

<style>
  .new-project {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
    max-width: 62ch;
  }

  .new-project h1 {
    margin-bottom: 8px;
    overflow-wrap: anywhere;
  }

  .new-project h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .intro {
    margin: 0 0 18px;
  }

  .new-project-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .new-project-form .notice {
    margin: 0;
  }

  .folder-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .folder-row input {
    flex: 1 1 16rem;
    min-width: 0;
  }

  .folder-row button {
    flex: none;
  }

  .target-path {
    margin: 0;
    color: var(--tenue);
    overflow-wrap: anywhere;
  }

  .form-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  @media (max-width: 560px) {
    .new-project {
      padding: 16px 14px 20px;
    }
  }
</style>
