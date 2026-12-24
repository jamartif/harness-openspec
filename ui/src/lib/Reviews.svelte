<script module lang="ts">
  import type { Finding, Review, ReviewKind } from './api';

  const KIND_ORDER: ReviewKind[] = [
    'comprehension',
    'simplicity',
    'design',
    'readiness',
    'diff',
  ];

  export function latestReviews(reviews: Review[]): Review[] {
    const groups = new Map<ReviewKind, Review[]>();
    for (const review of reviews) {
      const list = groups.get(review.kind) ?? [];
      list.push(review);
      groups.set(review.kind, list);
    }
    const kinds = [...groups.keys()].sort((a, b) => {
      const order =
        KIND_ORDER.indexOf(a) - KIND_ORDER.indexOf(b);
      return order !== 0 ? order : a.localeCompare(b);
    });
    const result: Review[] = [];
    for (const kind of kinds) {
      const list = groups.get(kind) ?? [];
      const maxRound = Math.max(...list.map((review) => review.round));
      result.push(...list.filter((review) => review.round === maxRound));
    }
    return result;
  }

  export function latestFindings(reviews: Review[]): Finding[] {
    return latestReviews(reviews)
      .flatMap((review) => review.findings)
      .map((finding, index) => ({ finding, index }))
      .sort(
        (a, b) =>
          Number(b.finding.blocking) - Number(a.finding.blocking) ||
          a.index - b.index,
      )
      .map((item) => item.finding);
  }

  export function latestBlockingFindings(reviews: Review[]): Finding[] {
    return latestFindings(reviews).filter((finding) => finding.blocking);
  }

  const KIND_LABELS: Record<ReviewKind, string> = {
    comprehension: 'Comprensión',
    simplicity: 'Simplicidad',
    design: 'Diseño',
    readiness: 'Preparación',
    diff: 'Diff',
  };
</script>

<script lang="ts">
  import InlineText from './InlineText.svelte';

  type Props = {
    reviews: Review[];
    title: string;
  };

  let { reviews, title }: Props = $props();

  const shownReviews = $derived(latestReviews(reviews));
  const findings = $derived(latestFindings(reviews));
</script>

<section class="reviews" aria-label={title}>
  <h2>{title}</h2>
  {#if shownReviews.length === 0}
    <p class="muted">Sin revisiones.</p>
  {:else}
    <ul class="review-summaries">
      {#each shownReviews as review, index (index)}
        <li>
          <p class="review-heading">
            <strong>{KIND_LABELS[review.kind] ?? review.kind}</strong>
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
            {finding.blocking ? 'Bloqueante' : 'Menor'}
          </p>
          <p><span class="label">Cita:</span> <InlineText text={finding.quote} /></p>
          <p><span class="label">Problema:</span> <InlineText text={finding.problem} /></p>
          {#if finding.suggestion.trim() !== ''}
            <p><span class="label">Sugerencia:</span> <InlineText text={finding.suggestion} /></p>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if shownReviews.length > 0}
    <p class="muted">Sin hallazgos.</p>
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
</style>
