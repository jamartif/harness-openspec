<script lang="ts">
  import type { Depth, Phase } from './api';
  import { trackStep, trackSteps } from './phases';

  type Props = {
    phase: Phase;
    resumePhase?: Phase | null;
    working: boolean;
    /** El trabajo se detuvo por un error: le toca al usuario. */
    stopped?: boolean;
    depth?: Depth;
  };

  let {
    phase,
    resumePhase = null,
    working,
    stopped = false,
    depth,
  }: Props = $props();

  const steps = $derived(trackSteps(depth));
  const stepIndex = $derived(trackStep(phase, resumePhase, depth));
  const currentIndex = $derived(
    stepIndex !== null && stepIndex < steps.length ? stepIndex : -1,
  );
  const currentTone = $derived.by(() => {
    if (
      stopped ||
      phase.name === 'awaitingScope' ||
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
  <ol class="track" class:full={depth === 'full'} aria-label="Progreso">
    {#each steps as label, index (index)}
      {@const isDecision = label === 'Tu decisión'}
      {@const isCurrent = index === currentIndex}
      {@const isDone = index < stepIndex}
      <li
        class="step"
        class:decision={isDecision}
        class:wide={label === 'Implementar'}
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

  .step.wide {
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

  /* Con nueve pasos los rótulos dejan de caber antes. */
  @container (max-width: 699.98px) {
    .full .step-label {
      font-size: 0;
    }

    .full .step.current .step-label {
      font-size: 12px;
    }
  }
</style>
