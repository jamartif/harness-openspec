<script module lang="ts">
  let nextScopeSummaryId = 0;
</script>

<script lang="ts">
  import type { ScopeProposal } from './api';
  import InlineText from './InlineText.svelte';
  import type { ScopeSelection } from './scope';

  type Props = {
    proposal: ScopeProposal;
    selection: ScopeSelection;
    disabled?: boolean;
    onChange: (selection: ScopeSelection) => void;
  };

  let { proposal, selection, disabled = false, onChange }: Props = $props();

  const uid = `scope-summary-${++nextScopeSummaryId}`;

  function choose(alternative: number) {
    onChange({ alternative, answers: [...selection.answers] });
  }

  function answer(index: number, value: string) {
    const answers = [...selection.answers];
    answers[index] = value;
    onChange({ alternative: selection.alternative, answers });
  }
</script>

<div class="scope-summary">
  <section>
    <h2>Para qué</h2>
    <p><InlineText text={proposal.goal} /></p>
  </section>

  <section>
    <h2>Qué incluye</h2>
    <ul>
      {#each proposal.included as item, index (index)}
        <li><InlineText text={item} /></li>
      {/each}
    </ul>
  </section>

  {#if proposal.excluded.length > 0}
    <section>
      <h2>Qué deja fuera</h2>
      <ul>
        {#each proposal.excluded as item, index (index)}
          <li><InlineText text={item} /></li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if proposal.alternatives.length > 1}
    <fieldset {disabled}>
      <legend>Cómo hacerlo</legend>
      {#each proposal.alternatives as alternative, index (index)}
        <label class="alternative">
          <input
            type="radio"
            name={`${uid}-alternative`}
            checked={selection.alternative === index}
            onchange={() => choose(index)}
          />
          <span class="alternative-text">
            <span>
              <strong><InlineText text={alternative.name} /></strong>
              {#if index === proposal.recommended}
                <span class="recommended">Recomendada</span>
              {/if}
            </span>
            <span><InlineText text={alternative.description} /></span>
            <span class="muted"><InlineText text={alternative.tradeoffs} /></span>
          </span>
        </label>
      {/each}
    </fieldset>
  {:else}
    <section>
      <h2>Cómo hacerlo</h2>
      {#each proposal.alternatives as alternative, index (index)}
        <p><strong><InlineText text={alternative.name} /></strong></p>
        <p><InlineText text={alternative.description} /></p>
        <p class="muted"><InlineText text={alternative.tradeoffs} /></p>
      {/each}
    </section>
  {/if}

  {#if proposal.questions.length > 0}
    <section>
      <h2>Lo que necesito saber</h2>
      {#each proposal.questions as item, index (index)}
        <div class="field question">
          <label for={`${uid}-question-${index}`}>{item.question}</label>
          <textarea
            id={`${uid}-question-${index}`}
            aria-describedby={`${uid}-assumption-${index}`}
            value={selection.answers[index] ?? ''}
            oninput={(event) => answer(index, event.currentTarget.value)}
            {disabled}
          ></textarea>
          <p id={`${uid}-assumption-${index}`} class="muted">
            Si no respondes: {item.assumption}
          </p>
        </div>
      {/each}
    </section>
  {/if}
</div>

<style>
  .scope-summary {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-width: 0;
    max-width: 72ch;
    overflow-wrap: anywhere;
  }

  section,
  fieldset {
    min-width: 0;
  }

  h2,
  legend {
    margin: 0 0 4px;
    padding: 0;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
  }

  p {
    margin: 0;
    white-space: pre-wrap;
  }

  ul {
    margin: 0;
    padding-left: 1.25em;
  }

  fieldset {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .alternative {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
    padding: 8px 0;
    border-top: 1px solid var(--linea);
    cursor: pointer;
  }

  .alternative input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  .alternative-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .recommended {
    margin-left: 6px;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .question + .question {
    margin-top: 12px;
  }

  .question textarea {
    min-height: 3rem;
  }
</style>
