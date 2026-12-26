<script module lang="ts">
  let nextSpecSummaryId = 0;
</script>

<script lang="ts">
  import type { Document, Run, SpecChange } from './api';
  import Markdown from './Markdown.svelte';
  import SpecChanges from './SpecChanges.svelte';
  import { unreadableReasonText } from './knowledge';

  type Props = {
    run: Run;
    documents?: Document[];
    specChanges?: SpecChange[];
    answers?: string[];
    disabled?: boolean;
    onAnswersChange?: (answers: string[]) => void;
  };

  let {
    run,
    documents = [],
    specChanges = [],
    answers = [],
    disabled = false,
    onAnswersChange,
  }: Props = $props();

  const uid = `spec-summary-${++nextSpecSummaryId}`;

  const change = $derived(run.change ?? null);
  const isBug = $derived(run.kind === 'bug');
  const isProject = $derived(run.kind === 'project');
  const projectSetup = $derived(
    Array.isArray(run.project?.setup) ? run.project.setup : [],
  );
  const projectChecks = $derived(
    Array.isArray(run.project?.checks) ? run.project.checks : [],
  );
  const diagnosis = $derived(change?.diagnosis ?? null);
  const overview = $derived.by(() => {
    const value = change?.overview;
    if (
      !value ||
      typeof value.why !== 'string' ||
      typeof value.what !== 'string' ||
      value.why.trim() === '' ||
      value.what.trim() === ''
    ) {
      return null;
    }
    return value;
  });
  const tasks = $derived(change?.tasks ?? []);
  const questions = $derived(change?.openQuestions ?? []);
  const unverified = $derived(
    (change?.unverified ?? []).filter(
      (item) => typeof item === 'string' && item.trim() !== '',
    ),
  );
  const knowledge = $derived(run.knowledge ?? null);
  const conflicts = $derived(
    Array.isArray(change?.conflicts) ? change.conflicts : [],
  );
  const unreadable = $derived(
    Array.isArray(knowledge?.unreadable) ? knowledge.unreadable : [],
  );
  const knowledgeSources = $derived.by(() => {
    const sources = Array.isArray(change?.sources) ? change.sources : [];
    const fragments = Array.isArray(knowledge?.fragments)
      ? knowledge.fragments
      : [];
    const result: Array<{
      id: string;
      use: string;
      fragment: (typeof fragments)[number];
    }> = [];
    for (const source of sources) {
      if (!source || typeof source.id !== 'string') continue;
      const fragment = fragments.find((item) => item.id === source.id);
      if (!fragment) continue;
      result.push({
        id: source.id,
        use: typeof source.use === 'string' ? source.use : '',
        fragment,
      });
    }
    return result;
  });
  const knowledgeNoneText = $derived.by(() => {
    const files =
      typeof knowledge?.files === 'number' ? knowledge.files : 0;
    if (files === 0) return 'No se ha podido leer ningún documento.';
    if (files === 1) {
      return 'Se ha consultado 1 documento y no afecta a esta petición.';
    }
    return `Se han consultado ${files} documentos y ninguno afecta a esta petición.`;
  });
  const unreadableText = $derived(
    unreadable.length === 1
      ? '1 documento no se ha podido leer'
      : `${unreadable.length} documentos no se han podido leer`,
  );
  const proposalDocument = $derived(
    documents.find((document) => document.path === 'proposal.md') ?? null,
  );
  const hasProposal = $derived(
    proposalDocument !== null &&
      (proposalDocument.content ?? '').trim() !== '',
  );
  const awaitingDecision = $derived(run.phase.name === 'awaitingSpec');

  function updateAnswer(index: number, value: string) {
    const next = questions.map((_, position) => answers[position] ?? '');
    next[index] = value;
    onAnswersChange?.(next);
  }
</script>

<div class="spec-summary">
  {#if change}
    <div class="summary">
      {#if isBug}
        {#if diagnosis}
          <section class="summary-block">
            <h2>Qué ocurre</h2>
            <Markdown source={diagnosis.observed ?? ''} />
          </section>
          <section class="summary-block">
            <h2>Qué debería ocurrir</h2>
            <Markdown source={diagnosis.expected ?? ''} />
          </section>
        {/if}

        {#if overview}
          <section class="summary-block">
            <h2>Por qué</h2>
            <Markdown source={overview.why} />
            {#if diagnosis && (diagnosis.cause ?? '').trim() !== ''}
              <details class="cause-details">
                <summary>La causa en el código</summary>
                <div class="cause-content">
                  <Markdown source={diagnosis.cause} />
                </div>
              </details>
            {/if}
          </section>
          <section class="summary-block">
            <h2>Qué se va a hacer</h2>
            <Markdown source={overview.what} />
          </section>
        {:else}
          {#if diagnosis && (diagnosis.cause ?? '').trim() !== ''}
            <section class="summary-block">
              <h2>Por qué</h2>
              <Markdown source={diagnosis.cause} />
            </section>
          {/if}
          <section class="summary-block">
            <h2>Qué se va a hacer</h2>
            {#if tasks.length > 0}
              <ul class="task-titles">
                {#each tasks as task, index (index)}
                  <li><Markdown source={task.title} /></li>
                {/each}
              </ul>
            {:else}
              <p class="muted">Sin tareas.</p>
            {/if}
          </section>
        {/if}
      {:else if overview}
        <section class="summary-block">
          <h2>Para qué</h2>
          <Markdown source={overview.why} />
        </section>
        <section class="summary-block">
          <h2>Qué se va a hacer</h2>
          <Markdown source={overview.what} />
        </section>
      {:else if hasProposal}
        <div class="summary-block proposal-content">
          <Markdown source={proposalDocument!.content} />
        </div>
      {:else if tasks.length > 0}
        <section class="summary-block">
          <h2>Qué se va a hacer</h2>
          <ul class="task-titles">
            {#each tasks as task, index (index)}
              <li><Markdown source={task.title} /></li>
            {/each}
          </ul>
        </section>
      {:else}
        <p class="muted">La propuesta no tiene datos guardados.</p>
      {/if}
      {#if unverified.length > 0}
        <section class="assumptions unverified" aria-label="Sin comprobar">
          <h2>
            {unverified.length === 1
              ? '1 dato sin comprobar'
              : `${unverified.length} datos sin comprobar`}
          </h2>
          <p class="muted unverified-note">
            El agente no ha podido verificar esto en el repositorio ni en los documentos.
          </p>
          {#each unverified as item, index (index)}
            <div class="assumption">
              <Markdown source={item} />
            </div>
          {/each}
        </section>
      {/if}
      {#if questions.length > 0}
        <section class="assumptions" aria-label="He supuesto">
          <h2>
            {questions.length === 1
              ? 'He supuesto una cosa'
              : `He supuesto ${questions.length} cosas`}
          </h2>
          {#each questions as question, index (index)}
            <div class="assumption">
              <Markdown source={question} />
              {#if awaitingDecision}
                <div class="field answer-field">
                  <label for={`${uid}-answer-${index}`}>
                    Tu respuesta
                    <span class="visually-hidden"> a la duda {index + 1}</span>
                  </label>
                  <textarea
                    id={`${uid}-answer-${index}`}
                    aria-describedby={`${uid}-answer-${index}-help`}
                    value={answers[index] ?? ''}
                    oninput={(event) =>
                      updateAnswer(index, event.currentTarget.value)}
                    {disabled}
                  ></textarea>
                  <p id={`${uid}-answer-${index}-help`} class="muted">
                    Vacía: vale lo que he supuesto
                  </p>
                </div>
              {/if}
            </div>
          {/each}
        </section>
      {/if}
      <SpecChanges {specChanges} />
    </div>
  {:else if hasProposal}
    <div class="summary">
      <div class="summary-block proposal-content">
        <Markdown source={proposalDocument!.content} />
      </div>
    </div>
  {:else}
    <p class="muted">La propuesta no tiene datos guardados.</p>
  {/if}

  {#if isProject}
    <section
      class="summary-block project-commands"
      aria-labelledby={`${uid}-commands`}
    >
      <h2 id={`${uid}-commands`}>Comandos que ejecutará la app</h2>
      <h3>Preparación</h3>
      {#if projectSetup.length === 0}
        <p class="muted">Sin comandos de preparación.</p>
      {:else}
        <ul class="project-command-list">
          {#each projectSetup as command, index (index)}
            <li>
              <pre class="project-command"><code>{command}</code></pre>
            </li>
          {/each}
        </ul>
      {/if}
      <h3>Comprobaciones</h3>
      {#if projectChecks.length === 0}
        <p class="muted">Sin comprobaciones.</p>
      {:else}
        <ul class="project-check-list">
          {#each projectChecks as check, index (index)}
            <li class="project-check">
              <p class="project-check-name">{check.name}</p>
              <pre class="project-command"><code>{check.command}</code></pre>
              {#if typeof check.fix === 'string' && check.fix.trim() !== ''}
                <p class="project-check-fix-label">Arreglo</p>
                <pre class="project-command"><code>{check.fix}</code></pre>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      <p class="hint project-commands-note">
        Al aprobar, se ejecutarán en tu Mac con tus permisos. Quedarán
        guardados en el proyecto.
      </p>
    </section>
  {/if}

  {#if knowledge}
    {#if conflicts.length > 0}
      <section class="assumptions" aria-label="Los documentos no coinciden">
        <h2>Los documentos no coinciden</h2>
        {#each conflicts as conflict, index (index)}
          <div class="assumption">
            <Markdown source={conflict} />
          </div>
        {/each}
      </section>
    {/if}

    {#if knowledgeSources.length > 0}
      <section
        class="summary-block knowledge-sources"
        aria-label="En qué documentos se apoya"
      >
        <h2>En qué documentos se apoya</h2>
        <ul class="source-list">
          {#each knowledgeSources as source, index (index)}
            <li class="source-item">
              <p class="source-citation">
                <span class="source-path">{source.fragment.path}</span>
                {#if source.fragment.section}
                  <span class="source-separator"> &gt; </span>
                  <span class="source-section">{source.fragment.section}</span>
                {/if}
                {#if typeof source.fragment.page === 'number'}
                  <span>, </span>
                  <span class="source-page">
                    página {source.fragment.page}
                  </span>
                {/if}
              </p>
              <p class="source-use">{source.use}</p>
              <details class="fragment-details">
                <summary>Leer el fragmento</summary>
                <pre class="fragment-text">{source.fragment.text}</pre>
              </details>
            </li>
          {/each}
        </ul>
      </section>
    {:else if conflicts.length === 0}
      <p class="muted knowledge-none">{knowledgeNoneText}</p>
    {/if}

    {#if unreadable.length > 0}
      <details class="unreadable-details">
        <summary>{unreadableText}</summary>
        <ul class="unreadable-list">
          {#each unreadable as item, index (index)}
            <li>{item.path} ({unreadableReasonText(item.reason)})</li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}

</div>

<style>
  .spec-summary {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
  }

  .summary {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .summary-block {
    min-width: 0;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
    letter-spacing: normal;
  }

  .cause-details {
    min-width: 0;
    margin-top: 8px;
  }

  .cause-details summary {
    cursor: pointer;
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }

  .cause-content {
    margin-top: 6px;
    min-width: 0;
  }

  .task-titles {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding-left: 1.25em;
    min-width: 0;
  }

  .task-titles li {
    min-width: 0;
  }

  .assumptions {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .assumptions h2 {
    margin: 0;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
  }

  .assumption {
    max-width: 64ch;
    margin: 0;
    padding: 2px 0 2px 14px;
    border-left: 3px solid var(--ojo);
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .unverified-note {
    margin: 0;
  }

  .assumption :global(.markdown p) {
    margin: 0;
  }

  .answer-field {
    margin-top: 8px;
  }

  .answer-field textarea {
    min-height: 3rem;
  }

  .answer-field p {
    margin: 0;
    font-size: 12.5px;
  }

  .project-commands {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .project-commands h2 {
    margin: 0;
  }

  .project-commands h3 {
    margin: 4px 0 0;
    color: var(--tinta);
    font-size: 13px;
    font-weight: 600;
  }

  .project-command-list,
  .project-check-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .project-check {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .project-check-name {
    margin: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .project-check-fix-label {
    margin: 2px 0 0;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .project-command {
    max-width: 100%;
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
    user-select: text;
  }

  .project-command code {
    font: inherit;
    white-space: inherit;
    overflow-wrap: inherit;
    word-break: inherit;
  }

  .project-commands-note {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .knowledge-sources h2 {
    margin: 0 0 6px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
  }

  .source-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .source-item {
    min-width: 0;
  }

  .source-citation,
  .source-use {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .source-citation {
    font-size: 13px;
  }

  .source-path,
  .source-section {
    font-weight: 600;
  }

  .source-use {
    margin-top: 2px;
    color: var(--tenue);
  }

  .fragment-details,
  .unreadable-details {
    min-width: 0;
    margin-top: 6px;
  }

  .fragment-details summary,
  .unreadable-details summary {
    cursor: pointer;
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .fragment-text {
    max-width: 100%;
    margin: 6px 0 0;
    padding: 12px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12.5px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .unreadable-list {
    margin: 6px 0 0;
    padding-left: 1.25rem;
    min-width: 0;
  }

  .unreadable-list li {
    overflow-wrap: anywhere;
  }

  .knowledge-none {
    margin: 0;
  }
</style>
