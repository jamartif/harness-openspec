<script lang="ts">
  import type { Phase } from './api';
  import { TRACK_STEPS, trackStep } from './phases';

  type Props = {
    phase: Phase;
    resumePhase?: Phase | null;
    working: boolean;
    /** El trabajo se detuvo por un error: le toca al usuario. */
    stopped?: boolean;
  };

  let { phase, resumePhase = null, working, stopped = false }: Props = $props();

  const stepIndex = $derived(trackStep(phase, resumePhase));
  const currentIndex = $derived(
    stepIndex !== null && stepIndex < TRACK_STEPS.length ? stepIndex : -1,
  );
  const currentTone = $derived.by(() => {
    if (
      stopped ||
      phase.name === 'awaitingSpec' ||
      phase.name === 'awaitingResult' ||
      phase.name === 'needsHelp'
    ) {
      return 'waiting';
    }
    return working ? 'working' : 'paused';
  });
</script>

{#if stepIndex !== null}
  <ol class="track" aria-label="Progreso">
    {#each TRACK_STEPS as label, index (index)}
      {@const isDecision = index === 2 || index === 5}
      {@const isCurrent = index === currentIndex}
      {@const isDone = index < stepIndex}
      <li
        class="step"
        class:decision={isDecision}
        class:current={isCurrent}
        class:done={isDone}
        class:waiting={isCurrent && currentTone === 'waiting'}
        class:working={isCurrent && currentTone === 'working'}
        class:paused={isCurrent && currentTone === 'paused'}
        aria-current={isCurrent ? 'step' : undefined}
      >
        <span class="step-label">{label}</span>
        {#if isDone}
          <span class="visually-hidden">hecho</span>
        {/if}
      </li>
    {/each}
  </ol>
{/if}

<style>
  .track {
    display: flex;
    align-items: center;
    margin: 16px 0 0;
    padding: 0;
    list-style: none;
    color: var(--tenue);
    font-size: 11.5px;
    letter-spacing: -0.01em;
    container-type: inline-size;
  }

  .step {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    min-width: 0;
  }

  .step:last-child {
    flex: none;
  }

  .step:nth-child(4) {
    flex: 1.25;
  }

  .step::before {
    content: '';
    z-index: 1;
    width: 12px;
    height: 12px;
    border: 2px solid var(--linea);
    border-radius: 9px;
    background: var(--lienzo);
  }

  .step:not(:last-child)::after {
    content: '';
    position: absolute;
    top: 5px;
    right: 0;
    left: 12px;
    height: 2px;
    background: var(--linea);
  }

  .step.decision::before {
    border-radius: 2px;
    transform: rotate(45deg);
  }

  .step.done::before {
    border-color: var(--tinta);
    background: var(--tinta);
  }

  .step.done::after {
    background: var(--tinta);
  }

  .step-label {
    white-space: nowrap;
  }

  .step.current.waiting {
    color: var(--turno);
    font-weight: 650;
  }

  .step.current.waiting::before {
    border-color: var(--turno);
    background: var(--turno);
    outline: 4px solid var(--turno-f);
  }

  .step.current.working {
    color: var(--maq);
    font-weight: 650;
  }

  .step.current.working::before {
    border-color: var(--maq);
    background: var(--maq-f);
    animation: track-pulse 1.6s ease-in-out infinite;
  }

  .step.current.paused {
    color: var(--tenue);
    font-weight: 650;
  }

  .step.current.paused::before {
    border-color: var(--tenue);
  }

  @keyframes track-pulse {
    0%,
    100% {
      outline: 0 solid transparent;
    }
    50% {
      outline: 3px solid var(--maq-f);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .step.current.working::before {
      animation: none;
    }
  }

  @container (max-width: 559.98px) {
    .step-label {
      font-size: 0;
    }

    .step.current .step-label {
      font-size: 12px;
    }
  }
</style>
