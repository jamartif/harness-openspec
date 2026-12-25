import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { makeRun, makeRunDetails } from '../test/fixtures';
import type { Change, RunAgent } from './api';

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

const agents: RunAgent[] = [
  {
    id: 'g1',
    name: 'UI',
    kind: 'implementer',
    paths: ['ui/'],
    stages: [],
    choice: null,
    skills: [],
    hash: 'h1',
  },
  {
    id: 'g2',
    name: 'Seguridad',
    kind: 'reviewer',
    paths: [],
    stages: ['diff'],
    choice: null,
    skills: [],
    hash: 'h2',
  },
];

function change(): Change {
  return {
    id: 'c1',
    title: 'Cambio',
    skipSpecs: false,
    openQuestions: [],
    tasks: [
      {
        title: 'Tarea de interfaz',
        instructions: '',
        files: ['ui/a.svelte'],
        commit: null,
        lastFailure: null,
        agent: 'g1',
      },
      {
        title: 'Tarea retirada',
        instructions: '',
        files: ['src/a.ts'],
        commit: null,
        lastFailure: null,
        agent: 'g9',
      },
    ],
  };
}

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
});

describe('RunView: agentes', () => {
  it('enumera agentes y lo que hacen, y muestra el agente de cada tarea', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
          change: change(),
          agents,
        }),
        working: false,
      }),
    );
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    const section = (
      await screen.findByRole('heading', { level: 2, name: 'Agentes' })
    ).closest('section')!;
    expect(within(section).getByText('UI')).toBeInTheDocument();
    expect(
      within(section).getByText('Implementa las tareas que toquen ui/'),
    ).toBeInTheDocument();
    expect(within(section).getByText('Seguridad')).toBeInTheDocument();
    expect(within(section).getByText('Revisa el resultado')).toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Tareas (2)' }));
    expect(screen.getByText('La hace UI')).toBeInTheDocument();
    expect(screen.getByText('La hace Agente retirado')).toBeInTheDocument();
  });

  it('muestra el nombre del agente propio en sus revisiones', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
          agents,
          specReviews: [
            {
              kind: 'custom',
              agent: 'g2',
              round: 2,
              summary: 'Revisión de seguridad ronda 2',
              findings: [],
            },
          ],
        }),
        working: false,
      }),
    );
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    await screen.findByRole('heading', { level: 2, name: 'Agentes' });
    await user.click(screen.getByRole('tab', { name: /Revisión/ }));
    expect(screen.getByText('Seguridad')).toBeInTheDocument();
    expect(screen.getByText('Ronda 2')).toBeInTheDocument();
    expect(
      screen.getByText('Revisión de seguridad ronda 2'),
    ).toBeInTheDocument();
  });

  it('una ejecución antigua sin agentes no muestra nada sobre agentes', async () => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
          change: change(),
        }),
        working: false,
      }),
    );
    render(RunView, { runId: 'r1', projectName: 'Tienda' });

    await screen.findByText(/Lo que pediste/);
    expect(
      screen.queryByRole('heading', { level: 2, name: 'Agentes' }),
    ).not.toBeInTheDocument();
  });
});
