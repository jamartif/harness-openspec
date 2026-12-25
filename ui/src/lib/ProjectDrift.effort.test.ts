import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import ProjectDrift from './ProjectDrift.svelte';
import { makeProject } from '../test/fixtures';

const { stateMock } = vi.hoisted(() => ({ stateMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, driftState: stateMock };
});

beforeEach(() => {
  localStorage.clear();
  stateMock.mockReset();
  stateMock.mockResolvedValue({
    working: false,
    done: 0,
    total: 0,
    report: null,
    stale: false,
    lastError: null,
  });
});

describe('ProjectDrift: esfuerzo', () => {
  it('indica el esfuerzo del modelo que revisa', async () => {
    const base = makeProject();
    const project = makeProject({
      models: {
        ...base.models,
        reviewer: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'high',
        },
      },
    });
    render(ProjectDrift, { project });
    await screen.findByText('Todavía no se ha comprobado.');
    expect(
      screen.getByText(
        /Usa el modelo que revisa \(claude-opus-5-6, esfuerzo alto, Claude\)\./,
      ),
    ).toBeInTheDocument();
  });
});
