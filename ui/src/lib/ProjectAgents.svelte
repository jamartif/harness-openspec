<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    agentTemplates,
    deleteAgent,
    toAppError,
    type AgentTemplate,
    type Project,
    type ProjectAgent,
  } from './api';
  import AgentForm from './AgentForm.svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import {
    agentModelText,
    agentTaskText,
    agentTemplateProblemText,
    agentTemplateWarnings,
    groupAgentTemplates,
    projectAgentSkillsText,
    type AgentFormPrefill,
  } from './agents';

  type Props = {
    project: Project;
    onBack?: () => void;
    onAgentsChanged?: (agents: ProjectAgent[]) => void;
  };

  let { project, onBack, onAgentsChanged }: Props = $props();

  type FormState = {
    agent: ProjectAgent | null;
    prefill: AgentFormPrefill | null;
  };

  let agents = $state<ProjectAgent[]>(untrack(() => project.agents ?? []));
  let actionError = $state<string | null>(null);
  let form = $state<FormState | null>(null);
  let browserOpen = $state(false);
  let templates = $state<AgentTemplate[] | null>(null);
  let templatesLoading = $state(false);
  let templatesError = $state<string | null>(null);
  let query = $state('');
  let deleteTarget = $state<{ id: string; name: string } | null>(null);
  let deleting = $state(false);
  let deleteError = $state<string | null>(null);
  let titleElement = $state<HTMLHeadingElement>();

  let destroyed = false;
  let projectGeneration = 0;
  let loadSeq = 0;
  let opener: HTMLElement | null = null;

  const projectId = $derived(project.id);
  const activeSkills = $derived(project.skills ?? []);
  const groups = $derived(groupAgentTemplates(templates ?? [], query));

  function readErrorMessage(error: unknown): string {
    return toAppError(error).message;
  }

  function notify(next: ProjectAgent[]) {
    onAgentsChanged?.(
      next.map((agent) => ({
        ...agent,
        paths: [...(agent.paths ?? [])],
        stages: [...(agent.stages ?? [])],
        skills: [...(agent.skills ?? [])],
        choice: agent.choice ? { ...agent.choice } : null,
      })),
    );
  }

  function setAgents(next: ProjectAgent[]) {
    agents = next;
    notify(next);
  }

  async function restoreFocus() {
    await tick();
    if (destroyed) return;
    const fallback =
      document.getElementById('open-agent-templates') ?? titleElement;
    if (opener && opener.isConnected) opener.focus();
    else fallback?.focus();
  }

  function rememberOpener(event?: Event) {
    if (event?.currentTarget instanceof HTMLElement) {
      opener = event.currentTarget;
      return;
    }
    opener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
  }

  function openCreate(event?: Event) {
    actionError = null;
    rememberOpener(event);
    browserOpen = false;
    form = { agent: null, prefill: null };
  }

  function openEdit(agent: ProjectAgent, event?: Event) {
    actionError = null;
    rememberOpener(event);
    browserOpen = false;
    form = { agent, prefill: null };
  }

  async function loadTemplates() {
    const id = project.id;
    const generation = projectGeneration;
    const current = ++loadSeq;
    templatesLoading = true;
    templatesError = null;
    try {
      const result = await agentTemplates(id);
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        id !== project.id
      ) {
        return;
      }
      templates = result;
      templatesLoading = false;
    } catch (error) {
      if (
        destroyed ||
        generation !== projectGeneration ||
        current !== loadSeq ||
        id !== project.id
      ) {
        return;
      }
      templatesError = readErrorMessage(error);
      templatesLoading = false;
    }
  }

  function openTemplates(event?: Event) {
    actionError = null;
    rememberOpener(event);
    form = null;
    browserOpen = true;
    if (templates === null && !templatesLoading) {
      void loadTemplates();
    }
  }

  function openFromTemplate(template: AgentTemplate, event?: Event) {
    const warnings = agentTemplateWarnings(template);
    rememberOpener(event);
    browserOpen = false;
    actionError = null;
    form = {
      agent: null,
      prefill: {
        name: template.name,
        instructions: template.instructions,
        warnings,
      },
    };
  }

  async function closeForm() {
    form = null;
    await restoreFocus();
  }

  function handleSaved(next: ProjectAgent[]) {
    form = null;
    actionError = null;
    setAgents(next);
    void restoreFocus();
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
      const result = await deleteAgent(project.id, target.id);
      if (destroyed || generation !== projectGeneration) return;
      deleteTarget = null;
      setAgents(result);
    } catch (error) {
      if (destroyed || generation !== projectGeneration) return;
      deleteError = readErrorMessage(error);
    } finally {
      if (!destroyed && generation === projectGeneration) deleting = false;
    }
  }

  $effect(() => {
    const id = projectId;
    untrack(() => {
      void id;
      projectGeneration += 1;
      loadSeq += 1;
      actionError = null;
      form = null;
      browserOpen = false;
      templates = null;
      templatesLoading = false;
      templatesError = null;
      query = '';
      deleteTarget = null;
      deleting = false;
      deleteError = null;
      agents = project.agents ?? [];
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
  });
</script>

<section class="project-agents" aria-labelledby="project-agents-title">
  <header class="agents-head">
    {#if onBack}
      <button type="button" class="back-button" onclick={onBack}>
        Volver a {project.name}
      </button>
    {/if}
    <h1 id="project-agents-title" tabindex="-1" bind:this={titleElement}>
      Agentes de {project.name}
    </h1>
    <p class="hint">
      Los agentes propios implementan las tareas que tocan sus rutas o suman una
      revisión. Los cambios solo afectan a este proyecto.
    </p>
  </header>

  {#if actionError}
    <p class="notice error" role="alert">{actionError}</p>
  {/if}

  <section class="agents-section" aria-labelledby="own-agents-title">
    <h2 id="own-agents-title">Tus agentes</h2>
    <div class="own-actions">
      <button
        type="button"
        id="create-agent"
        class:primary={!form}
        onclick={(event) => openCreate(event)}
      >
        Crear agente
      </button>
      <button
        type="button"
        id="open-agent-templates"
        onclick={(event) => openTemplates(event)}
      >
        Partir de uno existente
      </button>
    </div>

    {#if agents.length === 0 && !form && !browserOpen}
      <p class="muted empty-agents">
        Crea un agente con sus instrucciones para encargarle ciertas tareas o
        pedirle que revise la propuesta o el resultado.
      </p>
    {/if}

    {#if form}
      {#if form.agent}
        {#key form.agent.id}
          <AgentForm
            {project}
            agent={form.agent}
            prefill={form.prefill}
            onSaved={handleSaved}
            onCancel={() => void closeForm()}
          />
        {/key}
      {:else}
        <AgentForm
          {project}
          agent={null}
          prefill={form.prefill}
          onSaved={handleSaved}
          onCancel={() => void closeForm()}
        />
      {/if}
    {/if}

    {#if agents.length > 0}
      <div class="agent-list">
        {#each agents as agent (agent.id)}
          <article class="agent-card" aria-label={agent.name}>
            <div class="agent-card-head">
              <h3>{agent.name}</h3>
            </div>
            <p class="agent-does">{agentTaskText(agent)}</p>
            <p class="agent-model">{agentModelText(agent)}</p>
            <p class="agent-skills">
              {projectAgentSkillsText(agent, activeSkills)}
            </p>
            <div class="agent-actions">
              <button
                type="button"
                onclick={(event) => openEdit(agent, event)}
              >
                Editar
              </button>
              <button
                type="button"
                class="danger"
                onclick={() =>
                  openDelete({ id: agent.id, name: agent.name })}
              >
                Borrar
              </button>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>

  {#if browserOpen}
    <section class="agents-section templates-section" aria-labelledby="agent-templates-title">
      <h2 id="agent-templates-title">Definiciones de agentes</h2>
      <p class="hint">
        Elige una definición instalada o de otro proyecto para rellenar el
        formulario. No se añade nada hasta que lo guardas.
      </p>
      <div class="search-field">
        <label for="agent-templates-search">Buscar</label>
        <input
          id="agent-templates-search"
          type="search"
          placeholder="Nombre, descripción u origen"
          bind:value={query}
        />
      </div>

      {#if templatesLoading && !templates}
        <p class="notice" role="status">Cargando definiciones…</p>
      {:else if templatesError}
        <div class="notice error" role="alert">
          <p>{templatesError}</p>
          <button type="button" onclick={() => void loadTemplates()}>
            Reintentar
          </button>
        </div>
      {:else if templates}
        {#if groups.length === 0}
          <p class="muted">
            {query.trim() !== ''
              ? 'Ninguna definición coincide con la búsqueda.'
              : 'No hay definiciones de agentes disponibles.'}
          </p>
        {:else}
          {#each groups as group, groupIndex (group.key)}
            <section
              class="template-group"
              aria-labelledby={`agent-template-group-${groupIndex}`}
            >
              <h3 id={`agent-template-group-${groupIndex}`}>{group.label}</h3>
              <ul class="template-list">
                {#each group.templates as template (template.id)}
                  <li class="template-card" aria-label={template.name}>
                    <div class="template-main">
                      <h4>{template.name}</h4>
                      <p class="template-description">{template.description}</p>
                    </div>
                    <div class="template-actions">
                      {#if template.problem}
                        <p class="template-problem">
                          {agentTemplateProblemText(template.problem)}
                        </p>
                      {:else}
                        <button
                          type="button"
                          onclick={(event) =>
                            openFromTemplate(template, event)}
                        >
                          Usar
                        </button>
                      {/if}
                    </div>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        {/if}
      {/if}
    </section>
  {/if}
</section>

<ConfirmDialog
  open={deleteTarget !== null}
  title={deleteTarget
    ? `¿Borrar el agente «${deleteTarget.name}»?`
    : '¿Borrar el agente?'}
  confirmLabel="Borrar"
  danger
  busy={deleting}
  error={deleteError}
  onConfirm={() => void confirmDelete()}
  onCancel={closeDelete}
>
  <p>
    Se quitará del proyecto. Las ejecuciones que ya hayan empezado seguirán
    usando la copia guardada del agente.
  </p>
</ConfirmDialog>

<style>
  .project-agents {
    height: 100%;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow-y: auto;
    padding: 22px 24px 24px;
    overflow-wrap: anywhere;
  }

  .agents-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    max-width: 72ch;
    margin-bottom: 16px;
  }

  .agents-head h1 {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .agents-head h1:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .agents-head .hint {
    margin: 0;
  }

  .back-button {
    max-width: 100%;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .agents-section {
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

  .own-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 8px;
  }

  .empty-agents {
    margin: 0 0 8px;
    max-width: 62ch;
  }

  .agent-list {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .agent-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 12px 2px;
    border-top: 1px solid var(--linea);
  }

  .agent-does,
  .agent-model,
  .agent-skills {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .agent-model,
  .agent-skills {
    color: var(--tenue);
  }

  .agent-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin-top: 4px;
  }

  .agent-actions button {
    max-width: 100%;
  }

  .templates-section {
    padding-top: 4px;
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

  .template-group {
    min-width: 0;
    margin-top: 12px;
  }

  .template-group h3 {
    margin: 0 0 2px;
  }

  .template-list {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .template-card {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 16px;
    min-width: 0;
    padding: 12px 2px;
    border-top: 1px solid var(--linea);
  }

  .template-main {
    flex: 1 1 16rem;
    min-width: 0;
  }

  .template-description {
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

  .template-actions {
    min-width: 0;
    max-width: 100%;
  }

  .template-problem {
    margin: 0;
    max-width: 100%;
    color: var(--ojo);
    font-size: 13px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .notice {
    max-width: 72ch;
  }

  @media (max-width: 560px) {
    .project-agents {
      padding: 16px 14px 20px;
    }

    .template-card {
      flex-direction: column;
      align-items: stretch;
    }

    .template-actions {
      width: 100%;
    }
  }
</style>
