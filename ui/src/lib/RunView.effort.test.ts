import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen } from '@testing-library/svelte';
import { makeRun, makeRunDetails, defaultModels } from '../test/fixtures';
import type { Change } from './api';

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

function makeChange(tasks: number): Change {
  return {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: [],
    tasks: Array.from({ length: tasks }, (_, index) => ({
      title: `Tarea ${index + 1}`,
      instructions: '',
      files: [],
      commit: null,
      lastFailure: null,
    })),
  };
}

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('RunView: esfuerzo en la barra', () => {
  it('muestra el esfuerzo del modelo de la fase en la nota', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    const models = defaultModels();
    models.drafter = {
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    };
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' }, models }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    const view = render(RunView, { runId: 'r1' });
    await flushMicrotasks();

    expect(
      screen.getByText('claude-opus-5-6, esfuerzo alto con Claude, 5 s'),
    ).toBeInTheDocument();
    view.unmount();
  });

  it('con refuerzo del mismo modelo y otro esfuerzo usa su esfuerzo al tercer intento', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    const models = defaultModels();
    models.implementer = { cli: 'claude', model: 'claude-opus-5-6' };
    models.escalation = {
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    };
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          phase: { name: 'implementing', task: 0, attempt: 3 },
          change: makeChange(3),
          models,
        }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    const view = render(RunView, { runId: 'r1' });
    await flushMicrotasks();

    expect(
      screen.getByText(
        'Implementa la tarea 1 de 3. Con el modelo de refuerzo',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText('claude-opus-5-6, esfuerzo alto con Claude, 5 s'),
    ).toBeInTheDocument();
    view.unmount();
  });
});
