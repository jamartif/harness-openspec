import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import { makeRun, makeRunDetails } from '../test/fixtures';
import type { RunDetails } from './api';

const { getRunMock, runEventsMock } = vi.hoisted(() => ({
  getRunMock: vi.fn(),
  runEventsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    getRun: getRunMock,
    runEvents: runEventsMock,
  };
});

import RunView from './RunView.svelte';

const skills = [
  {
    id: 'claude:diseno',
    name: 'Diseño',
    origin: { kind: 'claude' as const, label: 'Claude' },
    hash: 'h1',
    roles: ['drafter' as const, 'reviewer' as const],
    includeDocuments: false,
  },
];

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
});

function details(overrides: Partial<RunDetails> = {}): RunDetails {
  return makeRunDetails({
    run: makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      skills,
    }),
    working: false,
    ...overrides,
  });
}

describe('RunView: resumen con skills', () => {
  it('dice qué skills usa la ejecución y para qué función', async () => {
    getRunMock.mockResolvedValue(details());
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    expect(
      await screen.findByRole('heading', { level: 2, name: 'Skills' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Diseño')).toBeInTheDocument();
    expect(screen.getByText('para redactar y revisar')).toBeInTheDocument();
  });

  it('en una ejecución entregada las muestra en el resumen de entrega', async () => {
    getRunMock.mockResolvedValue(
      details({
        run: makeRun({
          id: 'r1',
          phase: { name: 'delivered' },
          skills,
        }),
      }),
    );
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    expect(
      await screen.findByRole('heading', {
        level: 2,
        name: 'La rama está en tu repositorio',
      }),
    ).toBeInTheDocument();
    expect(
      screen.getAllByRole('heading', { level: 3, name: 'Skills' }),
    ).toHaveLength(1);
    expect(screen.getByText('Diseño')).toBeInTheDocument();
    expect(screen.getByText('para redactar y revisar')).toBeInTheDocument();
  });

  it('sin skills no muestra el bloque', async () => {
    getRunMock.mockResolvedValue(
      details({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
        }),
      }),
    );
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    await screen.findByText(/Lo que pediste/);
    expect(
      screen.queryByRole('heading', { level: 2, name: 'Skills' }),
    ).not.toBeInTheDocument();
  });
});
