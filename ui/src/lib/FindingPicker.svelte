<script lang="ts">
  import type { GroupedFinding } from './findings';
  import { findingKey, joinReviewers } from './findings';
  import InlineText from './InlineText.svelte';

  type Props = {
    findings: GroupedFinding[];
    marked: string[];
    disabled?: boolean;
    onChange: (marked: string[]) => void;
  };

  let { findings, marked, disabled = false, onChange }: Props = $props();

  function toggle(key: string, checked: boolean) {
    onChange(
      checked ? [...marked, key] : marked.filter((item) => item !== key),
    );
  }
</script>

{#if findings.length > 0}
  <fieldset {disabled}>
    <legend>Hallazgos que quieres corregir</legend>
    {#each findings as finding, index (index)}
      {@const key = findingKey(finding)}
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

  label {
    display: flex;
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
</style>
