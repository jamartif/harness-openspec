<script lang="ts">
  import type { Document, Run } from './api';
  import Markdown from './Markdown.svelte';

  type Props = {
    run: Run;
    documents?: Document[];
  };

  let { run, documents = [] }: Props = $props();

  const change = $derived(run.change ?? null);
  const isBug = $derived(run.kind === 'bug');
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
  const proposalDocument = $derived(
    documents.find((document) => document.path === 'proposal.md') ?? null,
  );
  const hasProposal = $derived(
    proposalDocument !== null &&
      (proposalDocument.content ?? '').trim() !== '',
  );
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

  {#if change && questions.length > 0}
    <section class="assumptions" aria-label="He supuesto">
      <h2>
        {questions.length === 1
          ? 'He supuesto una cosa'
          : `He supuesto ${questions.length} cosas`}
      </h2>
      {#each questions as question, index (index)}
        <div class="assumption">
          <Markdown source={question} />
        </div>
      {/each}
    </section>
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
  }

  .assumption :global(.markdown p) {
    margin: 0;
  }
</style>
