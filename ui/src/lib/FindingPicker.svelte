<script lang="ts">
  import { tick } from 'svelte';
  import type { FindingRef } from './api';
  import type { GroupedFinding } from './findings';
  import { findingKey, findingRefs, joinReviewers } from './findings';
  import InlineText from './InlineText.svelte';

  type Props = {
    findings: GroupedFinding[];
    marked: string[];
    disabled?: boolean;
    onChange: (marked: string[]) => void;
    onDismiss?: (
      findings: FindingRef[],
      dismissed: boolean,
    ) => Promise<void> | void;
  };

  let {
    findings,
    marked,
    disabled = false,
    onChange,
    onDismiss,
  }: Props = $props();

  let sending = $state(false);
  let listEl = $state<HTMLFieldSetElement | undefined>(undefined);

  function toggle(key: string, checked: boolean) {
    onChange(
      checked ? [...marked, key] : marked.filter((item) => item !== key),
    );
  }

  async function dismiss(index: number, finding: GroupedFinding) {
    if (!onDismiss || sending) return;
    sending = true;
    try {
      await onDismiss(findingRefs(finding), true);
      const key = findingKey(finding);
      onChange(marked.filter((item) => item !== key));
    } catch {
      return;
    } finally {
      sending = false;
    }
    await tick();
    const buttons = listEl?.querySelectorAll<HTMLButtonElement>(
      '.dismiss-button',
    );
    if (buttons && buttons.length > 0) {
      buttons[Math.min(index, buttons.length - 1)]?.focus();
      return;
    }
    const summary = document.querySelector<HTMLElement>(
      'details.dismissed-findings summary',
    );
    if (summary) summary.focus();
    else document.querySelector<HTMLElement>('.decision-bar textarea')?.focus();
  }
</script>

{#if findings.length > 0}
  <fieldset {disabled} bind:this={listEl}>
    <legend>Hallazgos que quieres corregir</legend>
    {#each findings as finding, index (index)}
      {@const key = findingKey(finding)}
      <div class="finding-option">
        <label>
          <input
            type="checkbox"
            checked={marked.includes(key)}
            onchange={(event) => toggle(key, event.currentTarget.checked)}
          />
          <span>
            {#if finding.blocking}<strong>Bloqueante</strong>{/if}
            <InlineText text={finding.problem} />
            {#if (finding.reviewers?.length ?? 0) > 1}
              <span class="finding-reviewers">({joinReviewers(finding.reviewers!)})</span>
            {/if}
            {#if finding.since !== undefined}
              <span class="finding-since">Pendiente desde la ronda {finding.since}</span>
            {/if}
          </span>
        </label>
        {#if onDismiss}
          <button
            type="button"
            class="dismiss-button"
            aria-label={`No es un problema: ${finding.problem}`}
            disabled={disabled || sending}
            onclick={() => void dismiss(index, finding)}
          >
            No es un problema
          </button>
        {/if}
      </div>
    {/each}
  </fieldset>
{/if}

<style>
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    margin: 0 0 10px;
    padding: 0;
    border: 0;
  }

  legend {
    margin-bottom: 4px;
    padding: 0;
    font-weight: 600;
  }

  .finding-option {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
  }

  label {
    display: flex;
    flex: 1 1 12rem;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  input {
    flex: none;
    width: auto;
    min-height: 0;
    margin: 0;
    padding: 0;
  }

  strong {
    margin-right: 6px;
    color: var(--ojo);
  }

  .finding-reviewers,
  .finding-since {
    margin-left: 4px;
    color: var(--tenue);
  }

  .dismiss-button {
    flex: none;
    min-height: 0;
    max-width: 100%;
    padding: 2px 6px;
    border-color: transparent;
    background: transparent;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
    white-space: normal;
  }
</style>
