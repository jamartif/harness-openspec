import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ProjectUsage from './ProjectUsage.svelte';
import { makeProject } from '../test/fixtures';
import type { ImplementerUsage, ModelUsage, ProjectUsage as Usage } from './api';

const { projectUsageMock } = vi.hoisted(() => ({ projectUsageMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, projectUsage: projectUsageMock };
});

function implementer(
  overrides: Partial<ImplementerUsage> = {},
): ImplementerUsage {
  return {
    choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
    runs: 2,
    delivered: 1,
    tasks: 9,
    firstTry: 7,
    escalated: 1,
    blocking: 0,
    calls: 12,
    tokens: 90000,
    callsWithoutTokens: 0,
    costUsd: 4.68,
    callsWithoutCost: 3,
    ...overrides,
  };
}

function model(overrides: Partial<ModelUsage> = {}): ModelUsage {
  return {
    role: 'implementer',
    choice: { cli: 'codex', model: 'gpt-5.2-codex' },
    calls: 2,
    failed: 1,
    inputTokens: 0,
    outputTokens: 0,
    callsWithoutTokens: 2,
    costUsd: null,
    callsWithoutCost: 2,
    durationMs: 61000,
    ...overrides,
  };
}

function usage(
  report: Partial<Usage['report']> = {},
  warnings: string[] = [],
): Usage {
  return {
    report: {
      runs: 1200,
      mixedRuns: 0,
      implementers: [],
      models: [],
      ...report,
    },
    warnings,
  };
}

const project = makeProject({ id: 'p1', name: 'Tienda' });

beforeEach(() => {
  projectUsageMock.mockReset();
});

describe('ProjectUsage', () => {
  it('muestra las dos tablas con costes parciales y desconocidos', async () => {
    projectUsageMock.mockResolvedValue(
      usage({
        mixedRuns: 2,
        implementers: [
          implementer(),
          implementer({
            choice: { cli: 'codex', model: 'gpt-5.2-codex' },
            tasks: 0,
          }),
        ],
        models: [model()],
      }),
    );
    render(ProjectUsage, { project });

    expect(await screen.findByText('1.200 ejecuciones')).toBeInTheDocument();
    expect(
      screen.getByRole('heading', { level: 1, name: 'Uso de Tienda' }),
    ).toBeInTheDocument();
    const compare = screen.getByRole('table', {
      name: 'Modelos que implementan',
    });
    const rows = within(compare).getAllByRole('row');
    expect(rows[1]).toHaveTextContent('7 de 9');
    expect(rows[1]).toHaveTextContent('10.000');
    expect(rows[1]).toHaveTextContent('0,52 USD y 3 llamadas sin informar');
    expect(within(rows[2]).getAllByText('—')).toHaveLength(2);
    expect(
      screen.getByText('2 ejecuciones cambiaron de modelo a medias y no se comparan.'),
    ).toBeInTheDocument();

    const all = screen.getByRole('table', { name: 'Todos los modelos' });
    const cells = within(within(all).getAllByRole('row')[1]).getAllByRole(
      'cell',
    );
    expect(cells.map((cell) => cell.textContent?.trim()).slice(3, 7)).toEqual([
      'desconocido',
      'desconocido',
      'desconocido',
      '1 min 1 s',
    ]);
  });

  it('dice que no hay nada que medir y aun así muestra los avisos', async () => {
    projectUsageMock.mockResolvedValue(
      usage({ runs: 0 }, ['run-1: ilegible']),
    );
    render(ProjectUsage, { project });

    expect(
      await screen.findByText('Todavía no hay ejecuciones que medir.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/pueden ser de otro\s+proyecto:/),
    ).toBeInTheDocument();
    expect(screen.getByText('run-1: ilegible')).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
  });

  it('con llamadas pero sin ejecuciones muestra los modelos sin contar ejecuciones', async () => {
    projectUsageMock.mockResolvedValue(
      usage({ runs: 0, models: [model({ role: 'reviewer' })] }),
    );
    render(ProjectUsage, { project });

    expect(
      await screen.findByRole('table', { name: 'Todos los modelos' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Todavía no hay ejecuciones que medir.'),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(/^\d+ ejecuci/)).not.toBeInTheDocument();
  });

  it('muestra el error y permite reintentar', async () => {
    const user = userEvent.setup();
    projectUsageMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se ha podido leer.',
    });
    projectUsageMock.mockResolvedValue(usage({ runs: 0 }));
    render(ProjectUsage, { project });

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se ha podido leer.',
    );
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(
      await screen.findByText('Todavía no hay ejecuciones que medir.'),
    ).toBeInTheDocument();
  });

  it('descarta la respuesta de un proyecto anterior', async () => {
    let resolveFirst!: (value: Usage) => void;
    projectUsageMock.mockReturnValueOnce(
      new Promise<Usage>((resolve) => {
        resolveFirst = resolve;
      }),
    );
    projectUsageMock.mockResolvedValue(usage({ runs: 0 }));
    const { rerender } = render(ProjectUsage, { project });

    await rerender({ project: makeProject({ id: 'p2', name: 'Otro' }) });
    await screen.findByText('Todavía no hay ejecuciones que medir.');
    resolveFirst(usage({ runs: 3 }));
    await Promise.resolve();

    expect(screen.queryByText('3 ejecuciones')).not.toBeInTheDocument();
    expect(projectUsageMock).toHaveBeenLastCalledWith('p2');
  });
});
