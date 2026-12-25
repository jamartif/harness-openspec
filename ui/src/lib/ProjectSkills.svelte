<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    activateSkill,
    deactivateSkill,
    deleteOwnSkill,
    importSkill,
    pickFolder,
    projectSkills,
    readSkill,
    toAppError,
    type ActiveSkill,
    type Project,
    type ProjectSkill,
    type Role,
    type SkillInfo,
  } from './api';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import OwnSkillForm from './OwnSkillForm.svelte';
  import SkillDetail from './SkillDetail.svelte';
  import { integer } from './format';
  import {
    SKILL_ROLES,
    activeDocumentsLabel,
    activeSkillChars,
    activeSkillTokens,
    groupSkills,
    hasDocuments,
    problemText,
    skillTokens,
  } from './skills';

  type Props = {
    project: Project;
    onBack?: () => void;
    onSkillsChanged?: (skills: ActiveSkill[]) => void;
  };

  let { project, onBack, onSkillsChanged }: Props = $props();

  type DetailTarget =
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

  type FormState =
    | { kind: 'create' }
    | {
        kind: 'edit';
        id: string;
        snapshot: {
          name: string;
          description: string;
          instructions: string;
        };
      };

  let skills = $state<{ available: SkillInfo[]; active: ProjectSkill[] } | null>(
    null,
  );
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let query = $state('');
  let detail = $state<DetailTarget | null>(null);
  let form = $state<FormState | null>(null);
  let editLoadingId = $state<string | null>(null);
  let importing = $state(false);
  let deleteTarget = $state<{ id: string; name: string } | null>(null);
  let deleting = $state(false);
  let deleteError = $state<string | null>(null);
  let savingIds = $state<string[]>([]);
  let titleElement = $state<HTMLHeadingElement>();

  let destroyed = false;
  let projectGeneration = 0;
  let loadSeq = 0;
  let skillSeq: Record<string, number> = {};

  const projectId = $derived(project.id);
  const active = $derived(skills?.active ?? []);
  const availableList = $derived(skills?.available ?? []);
  const availableById = $derived(
    new Map(availableList.map((item) => [item.id, item])),
  );
  const activeIds = $derived(new Set(active.map((item) => item.id)));
  const availableWithoutActive = $derived(
    availableList.filter((item) => !activeIds.has(item.id)),
  );
  const groups = $derived(groupSkills(availableWithoutActive, query));
  const roleWarnings = $derived.by(() => {
    const warnings: string[] = [];
    for (const option of SKILL_ROLES) {
      const matching = active.filter((item) =>
        item.roles.includes(option.role),
      );
      if (matching.length === 0) continue;
      const chars = matching.reduce(
        (sum, item) => sum + activeSkillChars(item),
        0,
      );
      const tokens = skillTokens(chars);
      if (tokens > 20000) {
        warnings.push(
          `Las skills activas de ${option.label} gastan ≈ ${integer(tokens)} tokens en cada llamada.`,
        );
      }
    }
    return warnings;
  });

  const detailKey = $derived.by(() => {
    if (!detail) return '';
    if (detail.kind === 'available') {
      return `available:${detail.skill.id}:${detail.mode}:${detail.skill.hash}`;
    }
    return `active:${detail.skill.id}:${detail.skill.hash}`;
  });

  function readErrorMessage(error: unknown): string {
    return toAppError(error).message;
  }

  function notify(activeList: ProjectSkill[]) {
    onSkillsChanged?.(
      activeList.map((item) => ({
        id: item.id,
        name: item.name,
        description: item.description,
        origin: item.origin,
        hash: item.hash,
        roles: [...item.roles],
        includeDocuments: item.includeDocuments,
        instructionsChars: item.instructionsChars,
        documentsChars: item.documentsChars,
      })),
    );
  }

  function setActive(next: ProjectSkill[]) {
    skills = { available: skills?.available ?? [], active: next };
    notify(next);
  }

  function updateActiveField(id: string, patch: Partial<ProjectSkill>) {
    if (!skills) return;
    const next = skills.active.map((item) =>
      item.id === id ? { ...item, ...patch } : item,
    );
    skills = { ...skills, active: next };
  }

  function applyActiveResultForSkill(id: string, result: ProjectSkill[]) {
    if (!skills) {
      setActive(result);
      return;
    }
    const updated = result.find((item) => item.id === id);
    let next: ProjectSkill[];
    if (!updated) {
      next = skills.active.filter((item) => item.id !== id);
    } else if (skills.active.some((item) => item.id === id)) {
      next = skills.active.map((item) => (item.id === id ? updated : item));
    } else {
      next = [...skills.active, updated];
    }
    skills = { ...skills, active: next };
    notify(next);
  }

  function addSaving(id: string) {
    if (!savingIds.includes(id)) savingIds = [...savingIds, id];
  }

  function removeSaving(id: string) {
    savingIds = savingIds.filter((item) => item !== id);
  }

  function nextToken(id: string): number {
    const token = (skillSeq[id] ?? 0) + 1;
    skillSeq[id] = token;
    return token;
  }

  function ignored(id: string, token: number, generation: number): boolean {
    return (
      destroyed ||
      generation !== projectGeneration ||
      skillSeq[id] !== token
    );
  }

  async function loadInitial(id: string) {
    const current = ++loadSeq;
    loading = true;
    loadError = null;
    try {
      const result = await projectSkills(id);
      if (destroyed || current !== loadSeq || id !== project.id) return;
      skills = result;
      loading = false;
    } catch (error) {
      if (destroyed || current !== loadSeq || id !== project.id) return;
      loadError = readErrorMessage(error);
      loading = false;
    }
  }

  async function refresh() {
    const id = project.id;
    const generation = projectGeneration;
    const current = ++loadSeq;
    try {
      const result = await projectSkills(id);
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        id !== project.id
      ) {
        return;
      }
      skills = result;
      loadError = null;
    } catch (error) {
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        id !== project.id
      ) {
        return;
      }
      actionError = readErrorMessage(error);
    }
  }

  async function reloadSkillInfo(id: string): Promise<SkillInfo | null> {
    const currentProjectId = project.id;
    const generation = projectGeneration;
    const current = ++loadSeq;
    try {
      const result = await projectSkills(currentProjectId);
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        currentProjectId !== project.id
      ) {
        return null;
      }
      skills = result;
      loadError = null;
      return result.available.find((item) => item.id === id) ?? null;
    } catch (error) {
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        currentProjectId !== project.id
      ) {
        return null;
      }
      throw toAppError(error);
    }
  }

  $effect(() => {
    const id = projectId;
    untrack(() => {
      projectGeneration += 1;
      loadSeq += 1;
      skillSeq = {};
      savingIds = [];
      detail = null;
      form = null;
      editLoadingId = null;
      importing = false;
      deleteTarget = null;
      deleting = false;
      deleteError = null;
      actionError = null;
      query = '';
      skills = null;
      loading = true;
      loadError = null;
      void loadInitial(id);
    });
  });

  onMount(() => {
    destroyed = false;
    void tick().then(() => {
      if (!destroyed) titleElement?.focus();
    });
  });

  onDestroy(() => {
    destroyed = true;
    projectGeneration += 1;
    loadSeq += 1;
    skillSeq = {};
  });

  function handleRoleChange(
    skill: ProjectSkill,
    role: Role,
    input: HTMLInputElement,
  ) {
    if (savingIds.includes(skill.id)) {
      input.checked = skill.roles.includes(role);
      return;
    }
    actionError = null;
    if (!input.checked && skill.roles.length === 1 && skill.roles.includes(role)) {
      input.checked = true;
      actionError = 'Elige al menos una función.';
      return;
    }
    void toggleRole(skill, role, input.checked);
  }

  async function toggleRole(skill: ProjectSkill, role: Role, checked: boolean) {
    if (savingIds.includes(skill.id)) return;
    actionError = null;
    const nextRoles = SKILL_ROLES.filter((option) =>
      option.role === role
        ? checked
        : skill.roles.includes(option.role),
    ).map((option) => option.role);
    if (nextRoles.length === 0) {
      updateActiveField(skill.id, { roles: [...skill.roles] });
      actionError = 'Elige al menos una función.';
      return;
    }
    const previous = [...skill.roles];
    updateActiveField(skill.id, { roles: nextRoles });
    const generation = projectGeneration;
    const token = nextToken(skill.id);
    addSaving(skill.id);
    try {
      const result = await activateSkill(
        project.id,
        skill.id,
        skill.hash,
        nextRoles,
        skill.includeDocuments,
      );
      if (ignored(skill.id, token, generation)) return;
      applyActiveResultForSkill(skill.id, result);
    } catch (error) {
      if (ignored(skill.id, token, generation)) return;
      updateActiveField(skill.id, { roles: previous });
      actionError = readErrorMessage(error);
    } finally {
      if (
        !destroyed &&
        generation === projectGeneration &&
        skillSeq[skill.id] === token
      ) {
        removeSaving(skill.id);
      }
    }
  }

  async function toggleDocuments(skill: ProjectSkill, checked: boolean) {
    if (savingIds.includes(skill.id)) return;
    actionError = null;
    const previous = skill.includeDocuments;
    updateActiveField(skill.id, { includeDocuments: checked });
    const generation = projectGeneration;
    const token = nextToken(skill.id);
    addSaving(skill.id);
    try {
      const result = await activateSkill(
        project.id,
        skill.id,
        skill.hash,
        skill.roles,
        checked,
      );
      if (ignored(skill.id, token, generation)) return;
      applyActiveResultForSkill(skill.id, result);
    } catch (error) {
      if (ignored(skill.id, token, generation)) return;
      updateActiveField(skill.id, { includeDocuments: previous });
      actionError = readErrorMessage(error);
    } finally {
      if (
        !destroyed &&
        generation === projectGeneration &&
        skillSeq[skill.id] === token
      ) {
        removeSaving(skill.id);
      }
    }
  }

  async function deactivate(skill: ProjectSkill) {
    if (savingIds.includes(skill.id)) return;
    actionError = null;
    const generation = projectGeneration;
    const token = nextToken(skill.id);
    addSaving(skill.id);
    try {
      await deactivateSkill(project.id, skill.id);
      if (ignored(skill.id, token, generation)) return;
      if (!skills) return;
      const next = skills.active.filter((item) => item.id !== skill.id);
      skills = { ...skills, active: next };
      notify(next);
    } catch (error) {
      if (ignored(skill.id, token, generation)) return;
      actionError = readErrorMessage(error);
    } finally {
      if (
        !destroyed &&
        generation === projectGeneration &&
        skillSeq[skill.id] === token
      ) {
        removeSaving(skill.id);
      }
    }
  }

  function openAvailable(
    info: SkillInfo,
    mode: 'activate' | 'update' = 'activate',
    activeSkill: ProjectSkill | null = null,
  ) {
    actionError = null;
    detail = { kind: 'available', skill: info, mode, active: activeSkill };
  }

  function openActive(skill: ProjectSkill) {
    actionError = null;
    detail = {
      kind: 'active',
      skill,
      info: availableById.get(skill.id) ?? null,
    };
  }

  async function closeDetail() {
    detail = null;
    await tick();
    if (!destroyed) titleElement?.focus();
  }

  function handleActivated(next: ProjectSkill[]) {
    setActive(next);
    detail = null;
    actionError = null;
  }

  function openUpdate(info: SkillInfo) {
    const current = active.find((item) => item.id === info.id) ?? null;
    openAvailable(info, 'update', current);
  }

  function openCreate() {
    actionError = null;
    detail = null;
    form = { kind: 'create' };
  }

  async function startEdit(id: string) {
    if (editLoadingId !== null) return;
    actionError = null;
    const generation = projectGeneration;
    editLoadingId = id;
    try {
      const snapshot = await readSkill(project.id, id, 'available');
      if (destroyed || generation !== projectGeneration) return;
      detail = null;
      form = {
        kind: 'edit',
        id,
        snapshot: {
          name: snapshot.name,
          description: snapshot.description,
          instructions: snapshot.instructions,
        },
      };
    } catch (error) {
      if (destroyed || generation !== projectGeneration) return;
      actionError = readErrorMessage(error);
    } finally {
      if (
        !destroyed &&
        generation === projectGeneration &&
        editLoadingId === id
      ) {
        editLoadingId = null;
      }
    }
  }

  function handleOwnSaved(_id: string) {
    form = null;
    void refresh();
  }

  async function importFolder() {
    if (importing) return;
    actionError = null;
    const generation = projectGeneration;
    importing = true;
    try {
      const path = await pickFolder();
      if (destroyed || generation !== projectGeneration) return;
      if (path === null) return;
      await importSkill(path);
      if (destroyed || generation !== projectGeneration) return;
      await refresh();
    } catch (error) {
      if (destroyed || generation !== projectGeneration) return;
      actionError = readErrorMessage(error);
    } finally {
      if (!destroyed && generation === projectGeneration) importing = false;
    }
  }

  function openDelete(target: { id: string; name: string }) {
    deleteError = null;
    deleteTarget = target;
  }

  function closeDelete() {
    if (deleting) return;
    deleteTarget = null;
    deleteError = null;
  }

  async function confirmDelete() {
    if (!deleteTarget || deleting) return;
    const target = deleteTarget;
    const generation = projectGeneration;
    deleting = true;
    deleteError = null;
    try {
      await deleteOwnSkill(target.id);
      if (destroyed || generation !== projectGeneration) return;
      deleteTarget = null;
      deleting = false;
      await refresh();
    } catch (error) {
      if (destroyed || generation !== projectGeneration) return;
      deleteError = readErrorMessage(error);
    } finally {
      if (!destroyed && generation === projectGeneration) deleting = false;
    }
  }
</script>

<section class="project-skills" aria-labelledby="skills-title">
  <header class="skills-head">
    {#if onBack}
      <button type="button" class="back-button" onclick={onBack}>
        Volver a {project.name}
      </button>
    {/if}
    <h1 id="skills-title" tabindex="-1" bind:this={titleElement}>
      Skills de {project.name}
    </h1>
    <p class="hint">
      Elige qué skills acompañan a los agentes en este proyecto. Cada una gasta
      tokens en cada llamada.
    </p>
  </header>

  {#if loadError}
    <div class="notice error" role="alert">
      <p>{loadError}</p>
      <button type="button" onclick={() => void loadInitial(project.id)}>
        Reintentar
      </button>
    </div>
  {:else if loading && !skills}
    <p class="notice" role="status">Cargando skills…</p>
  {:else if skills}
    {#if detail}
      {#key detailKey}
        <SkillDetail
          projectId={project.id}
          target={detail}
          onClose={() => void closeDetail()}
          onActivated={handleActivated}
          onReloadSkill={reloadSkillInfo}
        />
      {/key}
    {:else}
      {#if actionError}
        <p class="notice error" role="alert">{actionError}</p>
      {/if}

      <section class="skills-section" aria-labelledby="active-skills-title">
        <h2 id="active-skills-title">Activas</h2>
        {#if active.length === 0}
          <p class="muted">No hay skills activas.</p>
        {/if}
        <div class="skill-list">
          {#each active as item (item.id)}
            {@const info = availableById.get(item.id) ?? null}
            {@const saving = savingIds.includes(item.id)}
            <article class="skill-card active-skill" aria-label={item.name}>
              <div class="skill-card-head">
                <h3>{item.name}</h3>
                <span class="skill-origin">{item.origin.label}</span>
              </div>

              {#if item.status === 'changed'}
                {#if info}
                  <div class="skill-status">
                    <p class="notice warning">Hay una versión nueva.</p>
                    <button
                      type="button"
                      onclick={() => openUpdate(info)}
                      disabled={saving}
                    >
                      Ver la versión nueva
                    </button>
                  </div>
                {:else}
                  <p class="notice warning">Hay una versión nueva.</p>
                {/if}
              {:else if item.status === 'missing'}
                <p class="notice warning">
                  Ya no está donde estaba. Se sigue usando la copia guardada.
                </p>
              {/if}

              <fieldset class="role-options">
                <legend>Funciones</legend>
                {#each SKILL_ROLES as option (option.role)}
                  <label class="check-label">
                    <input
                      type="checkbox"
                      checked={item.roles.includes(option.role)}
                      disabled={saving}
                      onchange={(event) =>
                        handleRoleChange(item, option.role, event.currentTarget)}
                    />
                    <span>{option.label}</span>
                  </label>
                {/each}
              </fieldset>

              {#if hasDocuments(item, info)}
                <label class="check-label document-option">
                  <input
                    type="checkbox"
                    checked={item.includeDocuments}
                    disabled={saving}
                    onchange={(event) =>
                      void toggleDocuments(item, event.currentTarget.checked)}
                  />
                  <span>{activeDocumentsLabel(item, info)}</span>
                </label>
              {/if}

              <p class="skill-tokens">
                ≈ {integer(activeSkillTokens(item))} tokens por llamada
              </p>

              <div class="skill-actions">
                <button
                  type="button"
                  onclick={() => openActive(item)}
                  disabled={saving}
                >
                  Ver
                </button>
                <button
                  type="button"
                  onclick={() => void deactivate(item)}
                  disabled={saving}
                >
                  Quitar
                </button>
                {#if item.origin.kind === 'own' && item.status !== 'missing'}
                  <button
                    type="button"
                    onclick={() => void startEdit(item.id)}
                    disabled={saving || editLoadingId !== null}
                  >
                    Editar
                  </button>
                  <button
                    type="button"
                    class="danger"
                    onclick={() => openDelete({ id: item.id, name: item.name })}
                    disabled={saving}
                  >
                    Borrar
                  </button>
                {/if}
              </div>
            </article>
          {/each}
        </div>

        {#each roleWarnings as warning, index (index)}
          <p class="notice warning" role="status">{warning}</p>
        {/each}
      </section>

      <section class="skills-section" aria-labelledby="own-skills-title">
        <h2 id="own-skills-title">Tus skills</h2>
        <div class="own-actions">
          <button
            type="button"
            onclick={openCreate}
            disabled={importing}
          >
            Crear skill
          </button>
          <button
            type="button"
            onclick={() => void importFolder()}
            disabled={importing}
          >
            {importing ? 'Importando…' : 'Importar carpeta'}
          </button>
        </div>
        {#if form}
          {#if form.kind === 'edit'}
            {#key form.id}
              <OwnSkillForm
                skill={{
                  id: form.id,
                  name: form.snapshot.name,
                  description: form.snapshot.description,
                  instructions: form.snapshot.instructions,
                }}
                onSaved={handleOwnSaved}
                onCancel={() => (form = null)}
              />
            {/key}
          {:else}
            <OwnSkillForm
              skill={null}
              onSaved={handleOwnSaved}
              onCancel={() => (form = null)}
            />
          {/if}
        {/if}
      </section>

      <section class="skills-section" aria-labelledby="available-skills-title">
        <h2 id="available-skills-title">Disponibles</h2>
        <div class="search-field">
          <label for="skills-search">Buscar</label>
          <input
            id="skills-search"
            type="search"
            placeholder="Nombre, descripción u origen"
            bind:value={query}
          />
        </div>

        {#if groups.length === 0}
          <p class="muted">
            {query.trim() !== ''
              ? 'Ninguna skill coincide con la búsqueda.'
              : 'No hay skills disponibles.'}
          </p>
        {:else}
          {#each groups as group, groupIndex (group.key)}
            <section
              class="skill-group"
              aria-labelledby={`skill-group-${groupIndex}`}
            >
              <h3 id={`skill-group-${groupIndex}`}>{group.label}</h3>
              <ul class="skill-list">
                {#each group.skills as info (info.id)}
                  <li class="skill-card available-skill" aria-label={info.name}>
                    <div class="skill-card-main">
                      <h4>{info.name}</h4>
                      <p class="skill-description">{info.description}</p>
                    </div>
                    <div class="skill-actions">
                      {#if info.problem}
                        <p class="skill-problem">{problemText(info.problem)}</p>
                      {:else}
                        <button
                          type="button"
                          onclick={() => openAvailable(info)}
                        >
                          Ver y activar
                        </button>
                      {/if}
                      {#if info.origin.kind === 'own'}
                        <button
                          type="button"
                          onclick={() => void startEdit(info.id)}
                          disabled={editLoadingId !== null}
                        >
                          {editLoadingId === info.id
                            ? 'Abriendo…'
                            : 'Editar'}
                        </button>
                        <button
                          type="button"
                          class="danger"
                          onclick={() =>
                            openDelete({ id: info.id, name: info.name })}
                        >
                          Borrar
                        </button>
                      {/if}
                    </div>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        {/if}
      </section>
    {/if}
  {/if}
</section>

<ConfirmDialog
  open={deleteTarget !== null}
  title={deleteTarget
    ? `¿Borrar la skill «${deleteTarget.name}»?`
    : '¿Borrar la skill?'}
  confirmLabel="Borrar"
  danger
  busy={deleting}
  error={deleteError}
  onConfirm={() => void confirmDelete()}
  onCancel={closeDelete}
>
  <p>
    Se quitará de tus skills. Los proyectos que ya la tengan activa seguirán
    usando su copia guardada.
  </p>
</ConfirmDialog>

<style>
  .project-skills {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
    overflow-wrap: anywhere;
  }

  .skills-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    max-width: 72ch;
    margin-bottom: 16px;
  }

  .skills-head h1 {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .skills-head h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .skills-head .hint {
    margin: 0;
  }

  .back-button {
    max-width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .skills-section {
    min-width: 0;
    margin-bottom: 22px;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 15px;
    font-weight: 650;
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  h4 {
    margin: 0 0 2px;
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.35;
  }

  .skill-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .skill-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px 2px;
    border-top: 1px solid var(--linea);
  }

  .skill-card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
  }

  .skill-origin {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .skill-status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-width: 0;
  }

  .skill-status .notice,
  .active-skill > .notice {
    margin: 0;
  }

  .role-options {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .role-options legend {
    float: left;
    margin-right: 2px;
    padding: 0;
    color: var(--tenue);
    font-size: 12.5px;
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

  .document-option {
    align-self: flex-start;
  }

  .skill-tokens {
    margin: 0;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .skill-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .skill-actions button {
    max-width: 100%;
  }

  .available-skill {
    flex-direction: row;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 16px;
  }

  .skill-card-main {
    flex: 1 1 16rem;
    min-width: 0;
  }

  .skill-description {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--tenue);
    font-size: 13px;
    line-height: 1.4;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .skill-problem {
    margin: 0;
    max-width: 100%;
    color: var(--ojo);
    font-size: 13px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .skill-group {
    min-width: 0;
    margin-top: 12px;
  }

  .skill-group h3 {
    margin: 0 0 2px;
  }

  .own-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 4px;
  }

  .search-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    max-width: 32rem;
    margin-bottom: 12px;
  }

  .search-field label {
    font-size: 13px;
    font-weight: 600;
  }

  .notice {
    max-width: 72ch;
  }

  @media (max-width: 560px) {
    .project-skills {
      padding: 16px 14px 20px;
    }

    .available-skill {
      flex-direction: column;
      align-items: stretch;
    }

    .skill-actions {
      width: 100%;
    }
  }
</style>
