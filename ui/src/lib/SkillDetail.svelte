<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    activateSkill,
    readSkill,
    toAppError,
    type ProjectSkill,
    type Role,
    type SkillInfo,
    type SkillSnapshot,
  } from './api';
  import { integer } from './format';
  import {
    SKILL_ROLES,
    problemText,
    skillTokens,
    skillWarnings,
  } from './skills';

  type SkillDetailTarget =
    | {
        kind: 'available';
        skill: SkillInfo;
        mode: 'activate' | 'update';
        active: ProjectSkill | null;
      }
    | {
        kind: 'active';
        skill: ProjectSkill;
        info: SkillInfo | null;
      };

  type Props = {
    projectId: string;
    target: SkillDetailTarget;
    onClose: () => void;
    onActivated: (active: ProjectSkill[]) => void;
    onReloadSkill: (id: string) => Promise<SkillInfo | null>;
  };

  let {
    projectId,
    target,
    onClose,
    onActivated,
    onReloadSkill,
  }: Props = $props();

  const initialTarget = untrack(() => target);
  const targetId = initialTarget.skill.id;
  const mode = initialTarget.kind === 'available' ? initialTarget.mode : 'activate';
  const activeTarget =
    initialTarget.kind === 'active' ? initialTarget.skill : initialTarget.active;

  let info = $state<SkillInfo | null>(
    initialTarget.kind === 'available' ? initialTarget.skill : initialTarget.info,
  );
  let snapshot = $state<SkillSnapshot | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let submitError = $state<string | null>(null);
  let stale = $state(false);
  let submitting = $state(false);
  let reloading = $state(false);
  let heading = $state<HTMLHeadingElement>();
  let loadSeq = 0;
  let destroyed = false;

  const initialRoles: Role[] =
    initialTarget.kind === 'available' &&
    initialTarget.mode === 'update' &&
    initialTarget.active &&
    initialTarget.active.roles.length > 0
      ? [...initialTarget.active.roles]
      : ['implementer'];
  let roles = $state<Role[]>(initialRoles);
  let includeDocuments = $state(
    initialTarget.kind === 'available' &&
      initialTarget.mode === 'update' &&
      initialTarget.active
      ? initialTarget.active.includeDocuments
      : false,
  );

  async function loadSnapshot() {
    const current = ++loadSeq;
    loading = true;
    loadError = null;
    try {
      const result = await readSkill(
        projectId,
        targetId,
        initialTarget.kind === 'available' ? 'available' : 'active',
      );
      if (destroyed || current !== loadSeq) return;
      snapshot = result;
      loading = false;
    } catch (error) {
      if (destroyed || current !== loadSeq) return;
      loadError = toAppError(error).message;
      loading = false;
    }
  }

  onMount(() => {
    destroyed = false;
    void loadSnapshot();
    void tick().then(() => {
      if (!destroyed) heading?.focus();
    });
  });

  onDestroy(() => {
    destroyed = true;
    loadSeq += 1;
  });

  const originLabel = $derived(
    info?.origin.label ??
      (initialTarget.kind === 'active'
        ? initialTarget.skill.origin.label
        : initialTarget.skill.origin.label),
  );
  const locationText = $derived(
    info?.location ??
      (initialTarget.kind === 'active' && initialTarget.info
        ? initialTarget.info.location
        : null),
  );
  const instructionsChars = $derived(
    initialTarget.kind === 'active'
      ? initialTarget.skill.instructionsChars
      : (info?.instructionsChars ?? snapshot?.instructions.length ?? 0),
  );
  const documentsChars = $derived.by(() => {
    if (initialTarget.kind === 'active') {
      return initialTarget.skill.documentsChars;
    }
    if (info) return info.documentsChars;
    return (snapshot?.documents ?? []).reduce(
      (sum, document) => sum + document.text.length,
      0,
    );
  });
  const totalTokens = $derived(
    skillTokens(instructionsChars + documentsChars),
  );
  const warnings = $derived(info ? skillWarnings(info) : []);
  const documents = $derived(snapshot?.documents ?? []);
  const hasDocs = $derived(
    documents.length > 0 ||
      (info?.documents.length ?? 0) > 0 ||
      documentsChars > 0 ||
      (activeTarget?.documentsChars ?? 0) > 0,
  );
  const documentsTooLarge = $derived(info?.documentsTooLarge ?? false);
  const problem = $derived(info?.problem ?? null);
  const canSubmit = $derived(
    initialTarget.kind === 'available' && problem === null,
  );

  function updateRole(role: Role, checked: boolean) {
    const selected = checked
      ? [...roles, role]
      : roles.filter((item) => item !== role);
    roles = SKILL_ROLES.filter((option) =>
      selected.includes(option.role),
    ).map((option) => option.role);
  }

  async function activate() {
    if (submitting || !info) return;
    submitError = null;
    stale = false;
    if (problem !== null) {
      submitError = problemText(problem);
      return;
    }
    if (documentsTooLarge && includeDocuments) {
      submitError =
        'Los documentos de esta skill ocupan demasiado para incluirlos.';
      return;
    }
    submitting = true;
    try {
      const result = await activateSkill(
        projectId,
        targetId,
        info.hash,
        roles,
        includeDocuments,
      );
      if (destroyed) return;
      onActivated(result);
    } catch (error) {
      if (destroyed) return;
      const appError = toAppError(error);
      submitError = appError.message;
      stale = appError.code === 'stale';
    } finally {
      if (!destroyed) submitting = false;
    }
  }

  async function reload() {
    if (reloading) return;
    reloading = true;
    submitError = null;
    stale = false;
    const current = ++loadSeq;
    try {
      const latest = await onReloadSkill(targetId);
      if (destroyed || current !== loadSeq) return;
      if (!latest) {
        submitError = 'Esta skill ya no está.';
        return;
      }
      const result = await readSkill(projectId, latest.id, 'available');
      if (destroyed || current !== loadSeq) return;
      info = latest;
      snapshot = result;
      loadError = null;
    } catch (error) {
      if (destroyed || current !== loadSeq) return;
      submitError = toAppError(error).message;
    } finally {
      if (!destroyed && current === loadSeq) reloading = false;
    }
  }
</script>

<section class="skill-detail" aria-labelledby="skill-detail-title">
  <div class="detail-top">
    <button type="button" class="back-button" onclick={onClose}>
      Volver a las skills
    </button>
  </div>
  <h2 id="skill-detail-title" tabindex="-1" bind:this={heading}>
    {snapshot?.name || info?.name || activeTarget?.name || 'Skill'}
  </h2>
  {#if snapshot?.description || info?.description || activeTarget?.description}
    <p class="skill-description">
      {snapshot?.description || info?.description || activeTarget?.description}
    </p>
  {/if}

  <dl class="skill-meta">
    <div>
      <dt>Origen</dt>
      <dd>{originLabel}</dd>
    </div>
    <div>
      <dt>Ubicación</dt>
      <dd>
        {#if locationText}
          <code>{locationText}</code>
        {:else}
          Ya no está en su ubicación original.
        {/if}
      </dd>
    </div>
    <div>
      <dt>Tamaño</dt>
      <dd>
        {integer(instructionsChars)} caracteres de instrucciones y
        {integer(documentsChars)} de documentos (≈ {integer(totalTokens)} tokens)
      </dd>
    </div>
  </dl>

  {#if initialTarget.kind === 'active' && initialTarget.skill.roles.length === 0}
    <p class="hint">
      Sin función: solo la usan los agentes que la elijan.
    </p>
  {/if}

  {#if warnings.length > 0}
    <div class="skill-warnings">
      {#each warnings as warning, index (index)}
        <p class="notice warning">{warning}</p>
      {/each}
    </div>
  {/if}

  {#if problem}
    <p class="notice error" role="alert">{problemText(problem)}</p>
  {/if}

  {#if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void loadSnapshot()}>
        Reintentar
      </button>
    </div>
  {:else if loading}
    <p class="notice" role="status">Cargando skill…</p>
  {:else if snapshot}
    <section class="detail-section" aria-labelledby="skill-content-title">
      <h3 id="skill-content-title">Contenido</h3>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre
        class="skill-instructions"
        tabindex="0"
        aria-labelledby="skill-content-title">{snapshot.instructions}</pre>
    </section>

    {#if documents.length > 0}
      <section class="detail-section" aria-labelledby="skill-documents-title">
        <h3 id="skill-documents-title">Documentos</h3>
        <div class="skill-documents">
          {#each documents as document (document.path)}
            <details>
              <summary>{document.path}</summary>
              <pre>{document.text}</pre>
            </details>
          {/each}
        </div>
      </section>
    {/if}

    {#if initialTarget.kind === 'available'}
      {#if submitError}
        <div class="notice error" role="alert">
          <p>{submitError}</p>
          {#if stale}
            <button
              type="button"
              onclick={() => void reload()}
              disabled={reloading}
            >
              {reloading ? 'Cargando…' : 'Volver a cargar'}
            </button>
          {/if}
        </div>
      {/if}

      <div class="skill-activation">
        <fieldset class="role-options">
          <legend>Funciones</legend>
          {#each SKILL_ROLES as option (option.role)}
            <label class="check-label">
              <input
                type="checkbox"
                checked={roles.includes(option.role)}
                disabled={submitting}
                onchange={(event) =>
                  updateRole(option.role, event.currentTarget.checked)}
              />
              <span>{option.label}</span>
            </label>
          {/each}
        </fieldset>

        {#if roles.length === 0}
          <p class="hint">
            Sin función: solo la usan los agentes que la elijan.
          </p>
        {/if}

        {#if hasDocs}
          <label class="check-label document-option">
            <input
              type="checkbox"
              checked={includeDocuments}
              disabled={submitting || documentsTooLarge}
              onchange={(event) =>
                (includeDocuments = event.currentTarget.checked)}
            />
            <span>Incluir sus documentos</span>
          </label>
          {#if documentsTooLarge}
            <p class="hint">
              Los documentos de esta skill ocupan demasiado para incluirlos.
            </p>
          {/if}
        {/if}

        <div class="detail-actions">
          <button
            type="button"
            class="primary"
            onclick={() => void activate()}
            disabled={submitting || !canSubmit || loading}
          >
            {submitting
              ? mode === 'update'
                ? 'Actualizando…'
                : 'Activando…'
              : mode === 'update'
                ? 'Actualizar'
                : 'Activar'}
          </button>
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .skill-detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
    max-width: 80ch;
  }

  .detail-top {
    min-width: 0;
  }

  .back-button {
    max-width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }

  h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 650;
    overflow-wrap: anywhere;
  }

  h2:focus-visible,
  h3:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  h3 {
    margin: 0 0 6px;
    font-size: 14px;
    font-weight: 600;
  }

  .skill-description {
    margin: 0;
    color: var(--tenue);
    overflow-wrap: anywhere;
  }

  .skill-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    font-size: 13px;
  }

  .skill-meta > div {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    min-width: 0;
  }

  .skill-meta dt {
    flex: none;
    color: var(--tenue);
    font-weight: 600;
  }

  .skill-meta dd {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .skill-meta code {
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
  }

  .skill-warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .skill-warnings .notice {
    margin: 0;
  }

  .detail-section {
    min-width: 0;
  }

  .skill-instructions {
    max-width: 100%;
    position: relative;
    max-height: 50vh;
    overflow-y: auto;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--linea);
    border-radius: 8px;
    background: var(--cod);
    color: var(--tinta);
    font: 13px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .skill-documents {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  details {
    min-width: 0;
    padding: 6px 10px;
    border: 1px solid var(--linea);
    border-radius: 8px;
    background: var(--hoja);
  }

  summary {
    cursor: pointer;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  details pre {
    margin: 8px 0 2px;
    padding: 10px;
    border-radius: 6px;
    background: var(--cod);
    font: 12.5px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .skill-activation {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    min-width: 0;
    padding-top: 4px;
  }

  .role-options {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .role-options legend {
    margin-bottom: 4px;
    padding: 0;
    font-weight: 600;
  }

  .check-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    font-size: 13px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .check-label input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .detail-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .notice {
    margin: 0;
  }
</style>
