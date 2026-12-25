<script module lang="ts">
  import type { Finding, Review, ReviewKind, RunAgent } from './api';
  import { RETIRED_AGENT_NAME, agentName } from './agents';
  import {
    FINDING_SOURCE_KEY,
    groupFindings,
    type GroupedFinding,
    type SourcedFinding,
  } from './findings';

  const KIND_ORDER: ReviewKind[] = [
    'comprehension',
    'simplicity',
    'design',
    'readiness',
    'diff',
  ];

  const KIND_LABELS: Record<ReviewKind, string> = {
    comprehension: 'Comprensión',
    simplicity: 'Simplicidad',
    design: 'Diseño',
    readiness: 'Preparación',
    diff: 'Diff',
    custom: 'Agente',
  };

  export function reviewLabel(
    review: Review,
    agents: RunAgent[] = [],
  ): string {
    if (review.kind === 'custom') {
      return agentName(agents, review.agent) || RETIRED_AGENT_NAME;
    }
    return KIND_LABELS[review.kind] ?? review.kind;
  }

  type ReviewGroup = {
    kind: ReviewKind;
    agent: string | null;
    reviews: Review[];
    first: number;
  };

  function groupKey(review: Review): string {
    return `${review.kind}\u0000${review.agent ?? ''}`;
  }

  export function latestReviews(
    reviews: Review[],
    agents: RunAgent[] = [],
  ): Review[] {
    const groups = new Map<string, ReviewGroup>();
    reviews.forEach((review, index) => {
      const key = groupKey(review);
      let group = groups.get(key);
      if (!group) {
        group = {
          kind: review.kind,
          agent: review.agent ?? null,
          reviews: [],
          first: index,
        };
        groups.set(key, group);
      }
      group.reviews.push(review);
    });

    const agentOrder = new Map(agents.map((agent, index) => [agent.id, index]));
    const builtinOrder = (kind: ReviewKind): number => {
      if (kind === 'custom') return KIND_ORDER.length + 100;
      const index = KIND_ORDER.indexOf(kind);
      return index < 0 ? KIND_ORDER.length + 1 : index;
    };
    const customOrder = (agent: string | null): number => {
      if (!agent) return Number.MAX_SAFE_INTEGER;
      return agentOrder.get(agent) ?? Number.MAX_SAFE_INTEGER;
    };

    const sorted = [...groups.values()].sort((a, b) => {
      const aCustom = a.kind === 'custom';
      const bCustom = b.kind === 'custom';
      if (aCustom !== bCustom) return aCustom ? 1 : -1;
      if (aCustom) {
        const aIndex = customOrder(a.agent);
        const bIndex = customOrder(b.agent);
        if (aIndex !== bIndex) return aIndex - bIndex;
        return a.first - b.first;
      }
      const byKind = builtinOrder(a.kind) - builtinOrder(b.kind);
      if (byKind !== 0) return byKind;
      const byAgent = (a.agent ?? '').localeCompare(b.agent ?? '');
      return byAgent !== 0 ? byAgent : a.first - b.first;
    });

    const lastRound = Math.max(0, ...reviews.map((review) => review.round));
    const result: Review[] = [];
    for (const group of sorted) {
      const maxRound = Math.max(
        ...group.reviews.map((review) => review.round),
      );
      // Un agente retirado no participa en la última ronda: lo que dijo antes
      // ya se ha corregido o vuelto a revisar.
      if (group.kind === 'custom' && maxRound < lastRound) continue;
      result.push(
        ...group.reviews.filter((review) => review.round === maxRound),
      );
    }
    return result;
  }

  export function latestFindings(
    reviews: Review[],
    agents: RunAgent[] = [],
  ): GroupedFinding[] {
    return groupFindings(collectFindings(reviews, agents, false));
  }

  function collectFindings(
    reviews: Review[],
    agents: RunAgent[],
    dismissed: boolean,
  ): SourcedFinding[] {
    const entries: SourcedFinding[] = [];
    for (const review of latestReviews(reviews, agents)) {
      const needsSource =
        review.kind === 'custom' || (review.agent ?? '') !== '';
      const reviewer = reviewLabel(review, agents);
      const sourceId = `${review.kind}\u0000${review.agent ?? ''}`;
      review.findings.forEach((finding, index) => {
        if ((finding.dismissed === true) !== dismissed) return;
        let candidate: Finding = finding;
        if (needsSource) {
          candidate = { ...finding };
          Object.defineProperty(candidate, FINDING_SOURCE_KEY, {
            value: `${review.kind}\u0000${review.agent ?? ''}\u0000${review.round}\u0000${index}`,
            enumerable: false,
          });
        }
        entries.push({ sourceId, reviewer, finding: candidate });
      });
    }
    return entries;
  }

  export function latestDismissed(
    reviews: Review[],
    agents: RunAgent[] = [],
  ): GroupedFinding[] {
    return groupFindings(collectFindings(reviews, agents, true), {
      listSingleReviewer: true,
    });
  }

  export function latestBlockingFindings(
    reviews: Review[],
    agents: RunAgent[] = [],
  ): GroupedFinding[] {
    return latestFindings(reviews, agents).filter((finding) => finding.blocking);
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import type { FindingRef } from './api';
  import { findingRefs, joinReviewers } from './findings';
  import InlineText from './InlineText.svelte';

  type Props = {
    reviews: Review[];
    title: string;
    agents?: RunAgent[];
    outdated?: boolean;
    onDismiss?: (
      findings: FindingRef[],
      dismissed: boolean,
    ) => Promise<void> | void;
  };

  let {
    reviews,
    title,
    agents = [],
    outdated = false,
    onDismiss,
  }: Props = $props();

  let sending = $state(false);
  let rootEl = $state<HTMLElement | undefined>(undefined);
  let discardedSummary = $state<HTMLElement | undefined>(undefined);

  const shownReviews = $derived(latestReviews(reviews, agents));
  const findings = $derived(latestFindings(reviews, agents));
  const dismissed = $derived(latestDismissed(reviews, agents));
  const resolved = $derived(
    shownReviews.flatMap((review) => review.resolved ?? []),
  );

  async function changeDismissed(
    index: number,
    finding: GroupedFinding,
    dismissedNow: boolean,
  ) {
    if (sending || !onDismiss) return;
    sending = true;
    try {
      await onDismiss(findingRefs(finding), dismissedNow);
    } catch {
      return;
    } finally {
      sending = false;
    }
    await tick();
    if (dismissedNow) {
      const buttons = rootEl?.querySelectorAll<HTMLButtonElement>(
        'ul.findings .dismiss-button',
      );
      if (buttons && buttons.length > 0) {
        buttons[Math.min(index, buttons.length - 1)]?.focus();
        return;
      }
      discardedSummary?.focus();
      return;
    }
    const undoButtons = rootEl?.querySelectorAll<HTMLButtonElement>(
      '.dismissed-findings .dismiss-button',
    );
    if (undoButtons && undoButtons.length > 0) {
      undoButtons[Math.min(index, undoButtons.length - 1)]?.focus();
      return;
    }
    rootEl?.querySelector<HTMLButtonElement>(
      'ul.findings .dismiss-button',
    )?.focus();
  }
</script>

<section class="reviews" aria-label={title} bind:this={rootEl}>
  <h2>{title}</h2>
  {#if outdated && shownReviews.length > 0}
    <p class="outdated-note">
      Estas revisiones son de una versión anterior de la propuesta.
    </p>
  {/if}
  {#if shownReviews.length === 0}
    <p class="muted">Sin revisiones.</p>
  {:else}
    <ul class="review-summaries">
      {#each shownReviews as review, index (index)}
        <li>
          <p class="review-heading">
            <strong>{reviewLabel(review, agents)}</strong>
            <span class="muted">Ronda {review.round}</span>
          </p>
          <p class="review-summary"><InlineText text={review.summary} /></p>
        </li>
      {/each}
    </ul>
  {/if}

  {#if findings.length > 0}
    <h3>Hallazgos</h3>
    <ul class="findings">
      {#each findings as finding, index (index)}
        <li class="finding" class:blocking={finding.blocking}>
          <p class="finding-kind">
            {#if (finding.reviewers?.length ?? 0) > 1}
              {finding.blocking ? 'Bloqueante' : 'Menor'} · {joinReviewers(finding.reviewers!)}
            {:else}
              {finding.blocking ? 'Bloqueante' : 'Menor'}
            {/if}{#if finding.since !== undefined}{` · Pendiente desde la ronda ${finding.since}`}{/if}
          </p>
          <p><span class="label">Cita:</span> <InlineText text={finding.quote} /></p>
          <p><span class="label">Problema:</span> <InlineText text={finding.problem} /></p>
          {#if finding.suggestion.trim() !== ''}
            <p><span class="label">Sugerencia:</span> <InlineText text={finding.suggestion} /></p>
          {/if}
          {#if (finding.variants?.length ?? 0) > 0}
            <details class="finding-variants">
              <summary>
                {finding.variants!.length === 1
                  ? 'Otra redacción (1)'
                  : `Otras redacciones (${finding.variants!.length})`}
              </summary>
              {#each finding.variants! as variant, variantIndex (variantIndex)}
                <div class="finding-variant">
                  <p class="variant-reviewer">{variant.reviewer}</p>
                  <p><span class="label">Problema:</span> <InlineText text={variant.problem} /></p>
                  {#if variant.suggestion.trim() !== ''}
                    <p><span class="label">Sugerencia:</span> <InlineText text={variant.suggestion} /></p>
                  {/if}
                </div>
              {/each}
            </details>
          {/if}
          {#if onDismiss}
            <button
              type="button"
              class="dismiss-button"
              aria-label={`No es un problema: ${finding.problem}`}
              disabled={sending}
              onclick={() => void changeDismissed(index, finding, true)}
            >
              No es un problema
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if shownReviews.length > 0}
    <p class="muted">
      {dismissed.length > 0
        ? 'Sin hallazgos pendientes.'
        : 'Sin hallazgos.'}
    </p>
  {/if}

  {#if dismissed.length > 0}
    <details class="finding-variants dismissed-findings">
      <summary bind:this={discardedSummary}>Descartados ({dismissed.length})</summary>
      {#each dismissed as item, index (index)}
        <div class="finding-variant">
          <p class="variant-reviewer">{joinReviewers(item.reviewers ?? [])}</p>
          <p><span class="label">Problema:</span> <InlineText text={item.problem} /></p>
          {#if onDismiss}
            <button
              type="button"
              class="dismiss-button"
              aria-label={`Deshacer: ${item.problem}`}
              disabled={sending}
              onclick={() => void changeDismissed(index, item, false)}
            >
              Deshacer
            </button>
          {/if}
        </div>
      {/each}
    </details>
  {/if}

  {#if resolved.length > 0}
    <details class="finding-variants resolved-findings">
      <summary>Resueltos en esta ronda ({resolved.length})</summary>
      {#each resolved as item, index (index)}
        <div class="finding-variant">
          <p><InlineText text={item.problem} /></p>
          <p class="resolved-note"><InlineText text={item.note} /></p>
        </div>
      {/each}
    </details>
  {/if}
</section>

<style>
  .reviews {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  h3 {
    margin: 4px 0 0;
    font-size: 13px;
    font-weight: 600;
  }

  .outdated-note {
    margin: 0;
    color: var(--tenue);
    overflow-wrap: anywhere;
  }

  .review-summaries,
  .findings {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .review-heading {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .review-summary,
  .finding p {
    max-width: 82ch;
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .review-summary {
    margin-top: 2px;
    color: var(--tinta);
  }

  .finding {
    min-width: 0;
    padding: 2px 0 2px 14px;
    border-left: 3px solid var(--linea);
  }

  .finding.blocking {
    border-left-color: var(--ojo);
  }

  .finding-kind {
    font-weight: 600;
    color: var(--tenue);
  }

  .finding.blocking .finding-kind {
    color: var(--ojo);
  }

  .label {
    font-weight: 600;
  }

  .finding-variants {
    min-width: 0;
    margin-top: 6px;
  }

  .finding-variants summary {
    cursor: pointer;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .finding-variant {
    min-width: 0;
    margin-top: 6px;
    padding-left: 10px;
    border-left: 2px solid var(--linea);
  }

  .finding-variant .variant-reviewer {
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
  }

  .resolved-note {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .dismissed-findings .finding-variant p {
    max-width: 82ch;
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .dismiss-button {
    flex: none;
    min-height: 0;
    max-width: 100%;
    margin-top: 4px;
    padding: 2px 6px;
    border-color: transparent;
    background: transparent;
    color: var(--tenue);
    font-size: 12.5px;
    font-weight: 600;
    white-space: normal;
  }
</style>
