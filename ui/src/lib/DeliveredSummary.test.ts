import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import DeliveredSummary from './DeliveredSummary.svelte';
import { makeConfig, makeRun } from '../test/fixtures';

function deliveredRun(overrides: Parameters<typeof makeRun>[0] = {}) {
  return makeRun({
    id: 'r1',
    phase: { name: 'delivered' },
    project: makeConfig({
      repo: "/tmp/mi proyecto's",
      baseBranch: 'main',
    }),
    result: {
      files: [
        {
          path: 'src/envio.ts',
          status: 'modified',
          oldPath: null,
          onlyAdditions: false,
          binary: false,
        },
        {
          path: 'nuevo.ts',
          status: 'renamed',
          oldPath: 'viejo.ts',
          onlyAdditions: false,
          binary: false,
        },
      ],
      modifiedTests: [],
      extendedTests: [],
      checks: [],
    },
    calls: [
      {
        role: 'drafter',
        choice: { cli: 'claude', model: 'claude-opus-5-6' },
        usage: { costUsd: 0.0042, inputTokens: 100, outputTokens: null },
        durationMs: 1200,
        ok: true,
      },
      {
        role: 'implementer',
        choice: { cli: 'opencode', model: 'modelo-x' },
        usage: { costUsd: null, inputTokens: null, outputTokens: 50 },
        durationMs: 800,
        ok: false,
      },
    ],
    ...overrides,
  });
}

const commandsText =
  "git -C '/tmp/mi proyecto'\\''s' switch harness/r1\n" +
  "git -C '/tmp/mi proyecto'\\''s' log --oneline main..harness/r1\n" +
  "git -C '/tmp/mi proyecto'\\''s' diff main...harness/r1";

describe('DeliveredSummary', () => {
  it('muestra rama, órdenes, archivos y uso en tabla con total y coste desconocido', async () => {
    const user = userEvent.setup();
    const onCopy = vi.fn();
    render(DeliveredSummary, {
      run: deliveredRun(),
      commandsText,
      copyMessage: null,
      copyError: null,
      onCopy,
    });

    expect(
      screen.getByRole('heading', { name: 'La rama está en tu repositorio' }),
    ).toBeInTheDocument();
    expect(screen.getByText('harness/r1')).toBeInTheDocument();
    expect(
      screen.getByText(/La rama activa y los archivos del repositorio no han cambiado/),
    ).toBeInTheDocument();
    expect(screen.getByText(/No se hace push ni merge/)).toBeInTheDocument();
    expect(document.querySelector('pre.commands')?.textContent).toBe(commandsText);
    await user.click(screen.getByRole('button', { name: 'Copiar' }));
    expect(onCopy).toHaveBeenCalledTimes(1);

    expect(screen.getByText('src/envio.ts')).toBeInTheDocument();
    expect(screen.getByText(/renombrado desde viejo\.ts/)).toBeInTheDocument();
    expect(screen.queryByText(/→/)).not.toBeInTheDocument();

    const table = screen.getByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(rows).toHaveLength(3);
    expect(rows[1]).toHaveTextContent('Redactar');
    expect(rows[1]).toHaveTextContent('claude-opus-5-6');
    expect(rows[1]).toHaveTextContent('1 s');
    expect(rows[1]).toHaveTextContent('100');
    expect(rows[1]).toHaveTextContent('desconocido');
    expect(rows[1]).toHaveTextContent('0,0042 USD');
    expect(rows[2]).toHaveTextContent('No terminada');
    expect(
      screen.getByText('Coste total: 0,0042 USD (1 llamada sin coste informado)'),
    ).toBeInTheDocument();
  });

  it('muestra el estado de copia y la evidencia de reproducción', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        kind: 'bug',
        reproduction: {
          checks: [
            {
              name: 'tests',
              passed: false,
              failedBefore: false,
              outputTail: 'fallo anterior: esperaba 5 y llegó 0',
              durationMs: 100,
            },
          ],
          commit: 'abc123',
          testFiles: ['tests/envio.test.ts'],
          files: ['tests/envio.test.ts'],
        },
        result: {
          files: [],
          modifiedTests: [],
          extendedTests: [],
          checks: [
            {
              name: 'tests',
              passed: true,
              failedBefore: false,
              outputTail: '',
              durationMs: 1200,
            },
          ],
        },
      }),
      commandsText,
      copyMessage: 'Órdenes copiadas.',
      copyError: 'No se pudieron copiar.',
      onCopy: vi.fn(),
    });
    expect(screen.getByText('Órdenes copiadas.')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudieron copiar.');
    expect(
      screen.getByRole('heading', { name: 'La prueba de que está arreglado' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Antes fallaba')).toBeInTheDocument();
    const proof = screen
      .getByRole('heading', { name: 'La prueba de que está arreglado' })
      .closest('section')!;
    expect(within(proof).getByText('Correcta')).toBeInTheDocument();
  });
});
