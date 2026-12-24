import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/svelte';
import type { Phase } from './api';
import RunDot from './RunDot.svelte';

function renderDot(
  phase: Phase,
  overrides: Partial<{ working: boolean; taskCount: number; stopped: boolean }> = {},
) {
  return render(RunDot, {
    phase,
    working: overrides.working ?? false,
    taskCount: overrides.taskCount ?? 0,
    stopped: overrides.stopped ?? false,
  }).container.firstElementChild as HTMLElement;
}

describe('RunDot', () => {
  it('es decorativo y usa rombo lleno cuando espera al usuario', () => {
    for (const phase of [
      { name: 'awaitingSpec' },
      { name: 'awaitingResult' },
      { name: 'needsHelp' },
    ] satisfies Phase[]) {
      const dot = renderDot(phase);
      expect(dot).toHaveAttribute('aria-hidden', 'true');
      expect(dot).toHaveClass('waiting');
      expect(dot).toHaveAttribute('data-state', 'waiting');
    }
    const stopped = renderDot({ name: 'preparing' }, { stopped: true });
    expect(stopped).toHaveClass('waiting');
  });

  it('usa círculo lleno cuando trabaja', () => {
    for (const phase of [
      { name: 'preparing' },
      { name: 'drafting' },
      { name: 'reviewingSpec' },
      { name: 'implementing', task: 1, attempt: 1 },
      { name: 'reviewingDiff' },
      { name: 'delivering' },
    ] satisfies Phase[]) {
      const dot = renderDot(phase, { working: true });
      expect(dot).toHaveClass('working');
      expect(dot).toHaveAttribute('data-state', 'working');
    }
  });

  it('usa dos barras en pausa', () => {
    const paused = renderDot(
      { name: 'implementing', task: 2, attempt: 1 },
      { working: false },
    );
    expect(paused).toHaveClass('paused');
    expect(paused).toHaveAttribute('data-state', 'paused');
  });

  it('distingue entregada y descartada', () => {
    const delivered = renderDot({ name: 'delivered' });
    expect(delivered).toHaveClass('delivered');
    expect(delivered).toHaveAttribute('data-state', 'delivered');
    const discarded = renderDot({ name: 'discarded' });
    expect(discarded).toHaveClass('discarded');
    expect(discarded).toHaveAttribute('data-state', 'discarded');
  });
});
