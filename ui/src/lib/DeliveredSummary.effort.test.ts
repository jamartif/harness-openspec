import { describe, expect, it } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import DeliveredSummary from './DeliveredSummary.svelte';
import { makeConfig, makeRun } from '../test/fixtures';

function run() {
  return makeRun({
    id: 'r1',
    phase: { name: 'delivered' },
    project: makeConfig(),
    calls: [
      {
        role: 'drafter',
        choice: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'high',
        },
        usage: { costUsd: 0.01, inputTokens: 10, outputTokens: 5 },
        durationMs: 100,
        ok: true,
      },
      {
        role: 'reviewer',
        choice: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'low',
        },
        usage: {
          costUsd: 0.01,
          inputTokens: 10,
          outputTokens: 5,
          model: 'otro-nombre',
        },
        durationMs: 100,
        ok: true,
      },
    ],
  });
}

describe('DeliveredSummary: esfuerzo', () => {
  it('muestra el esfuerzo en el modelo de cada llamada', () => {
    render(DeliveredSummary, { run: run(), commandsText: 'git diff' });

    const table = screen.getByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(rows[1]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo alto',
    );
    expect(rows[2]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo bajo (otro-nombre)',
    );
  });
});
