import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import ProjectUsage from './ProjectUsage.svelte';
import { makeProject } from '../test/fixtures';
import type {
  ImplementerUsage,
  ModelUsage,
  ProjectUsage as Usage,
} from './api';

const { projectUsageMock } = vi.hoisted(() => ({ projectUsageMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, projectUsage: projectUsageMock };
});

function implementer(
  effort: string | null,
  runs: number,
): ImplementerUsage {
  return {
    choice: {
      cli: 'claude',
      model: 'claude-opus-5-6',
      ...(effort === null ? {} : { effort }),
    },
    runs,
    delivered: runs,
    tasks: runs * 2,
    firstTry: runs,
    escalated: 0,
    blocking: 0,
    calls: runs,
    tokens: 1000,
    callsWithoutTokens: 0,
    costUsd: 1,
    callsWithoutCost: 0,
  };
}

function model(effort: string | null, calls: number): ModelUsage {
  return {
    role: 'implementer',
    choice: {
      cli: 'claude',
      model: 'claude-opus-5-6',
      ...(effort === null ? {} : { effort }),
    },
    calls,
    failed: 0,
    inputTokens: 100,
    outputTokens: 20,
    callsWithoutTokens: 0,
    costUsd: 0.5,
    callsWithoutCost: 0,
    durationMs: 1000,
  };
}

const project = makeProject({ id: 'p1', name: 'Tienda' });

beforeEach(() => {
  projectUsageMock.mockReset();
});

describe('ProjectUsage: esfuerzo', () => {
  it('muestra filas distintas para dos esfuerzos del mismo modelo', async () => {
    const report: Usage = {
      report: {
        runs: 2,
        mixedRuns: 0,
        implementers: [implementer('high', 1), implementer('low', 1)],
        models: [model('high', 1), model('low', 2)],
      },
      warnings: [],
    };
    projectUsageMock.mockResolvedValue(report);
    render(ProjectUsage, { project });

    const compare = await screen.findByRole('table', {
      name: 'Modelos que implementan',
    });
    const compareRows = within(compare).getAllByRole('row');
    expect(compareRows).toHaveLength(3);
    expect(compareRows[1]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo alto con Claude',
    );
    expect(compareRows[2]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo bajo con Claude',
    );

    const all = screen.getByRole('table', { name: 'Todos los modelos' });
    const allRows = within(all).getAllByRole('row');
    expect(allRows).toHaveLength(3);
    expect(allRows[1]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo alto con Claude',
    );
    expect(allRows[2]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo bajo con Claude',
    );
  });

  it('distingue el mismo modelo con esfuerzo y sin esfuerzo', async () => {
    projectUsageMock.mockResolvedValue({
      report: {
        runs: 2,
        mixedRuns: 0,
        implementers: [implementer(null, 1), implementer('high', 1)],
        models: [model(null, 1), model('high', 1)],
      },
      warnings: [],
    });
    render(ProjectUsage, { project });

    const compare = await screen.findByRole('table', {
      name: 'Modelos que implementan',
    });
    const rows = within(compare).getAllByRole('row');
    expect(rows).toHaveLength(3);
    expect(rows[1]).toHaveTextContent('claude-opus-5-6 con Claude');
    expect(rows[2]).toHaveTextContent(
      'claude-opus-5-6, esfuerzo alto con Claude',
    );
  });
});
