<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { saveOwnSkill, toAppError } from './api';

  type OwnSkillDraft = {
    id: string;
    name: string;
    description: string;
    instructions: string;
  };

  type Props = {
    skill?: OwnSkillDraft | null;
    onSaved: (id: string) => void;
    onCancel: () => void;
  };

  let { skill = null, onSaved, onCancel }: Props = $props();

  const initialSkill = untrack(() => skill);
  let name = $state(initialSkill?.name ?? '');
  let description = $state(initialSkill?.description ?? '');
  let instructions = $state(initialSkill?.instructions ?? '');
  let fieldErrors = $state<Record<string, string>>({});
  let formError = $state<string | null>(null);
  let saving = $state(false);
  let destroyed = false;
  let nameInput = $state<HTMLInputElement>();

  onMount(() => nameInput?.focus());

  onDestroy(() => {
    destroyed = true;
  });

  function errorFor(field: string): string | undefined {
    return fieldErrors[field];
  }

  function errorId(field: string): string {
    return `own-skill-error-${field}`;
  }

  async function focusFirstError() {
    await tick();
    if (destroyed) return;
    for (const field of ['name', 'description', 'instructions']) {
      if (fieldErrors[field]) {
        document.getElementById(`own-skill-${field}`)?.focus();
        return;
      }
    }
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    saving = true;
    formError = null;
    fieldErrors = {};
    try {
      const id = await saveOwnSkill(
        initialSkill?.id ?? null,
        name,
        description,
        instructions,
      );
      if (destroyed) return;
      onSaved(id);
    } catch (error) {
      if (destroyed) return;
      const appError = toAppError(error);
      formError = appError.message;
      fieldErrors = appError.fields ?? {};
      await focusFirstError();
    } finally {
      if (!destroyed) saving = false;
    }
  }
</script>

<section class="own-skill-form" aria-labelledby="own-skill-form-title">
  <h3 id="own-skill-form-title">
    {initialSkill ? 'Editar skill' : 'Crear skill'}
  </h3>
  {#if formError}
    <p class="notice error" role="alert">{formError}</p>
  {/if}
  <form onsubmit={handleSubmit} novalidate>
    <div class="field">
      <label for="own-skill-name">Nombre</label>
      <input
        id="own-skill-name"
        bind:this={nameInput}
        type="text"
        maxlength="100"
        bind:value={name}
        disabled={saving}
        aria-invalid={errorFor('name') ? 'true' : undefined}
        aria-describedby={errorFor('name') ? errorId('name') : undefined}
      />
      {#if errorFor('name')}
        <p id={errorId('name')} class="field-error">{errorFor('name')}</p>
      {/if}
    </div>
    <div class="field">
      <label for="own-skill-description">Descripción</label>
      <textarea
        id="own-skill-description"
        rows="3"
        maxlength="2000"
        bind:value={description}
        disabled={saving}
        aria-invalid={errorFor('description') ? 'true' : undefined}
        aria-describedby={errorFor('description')
          ? errorId('description')
          : undefined}
      ></textarea>
      {#if errorFor('description')}
        <p id={errorId('description')} class="field-error">
          {errorFor('description')}
        </p>
      {/if}
    </div>
    <div class="field">
      <label for="own-skill-instructions">Instrucciones</label>
      <textarea
        id="own-skill-instructions"
        rows="10"
        maxlength="65536"
        bind:value={instructions}
        disabled={saving}
        aria-invalid={errorFor('instructions') ? 'true' : undefined}
        aria-describedby={errorFor('instructions')
          ? errorId('instructions')
          : undefined}
      ></textarea>
      {#if errorFor('instructions')}
        <p id={errorId('instructions')} class="field-error">
          {errorFor('instructions')}
        </p>
      {/if}
    </div>
    <div class="form-actions">
      <button type="submit" class="primary" disabled={saving}>
        {saving ? 'Guardando…' : 'Guardar'}
      </button>
      <button type="button" onclick={onCancel} disabled={saving}>
        Cancelar
      </button>
    </div>
  </form>
</section>

<style>
  .own-skill-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    max-width: 62ch;
    margin: 12px 0 6px;
    padding: 12px 14px;
    border: 1px solid var(--linea);
    border-radius: 10px;
    background: var(--hoja);
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .form-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
