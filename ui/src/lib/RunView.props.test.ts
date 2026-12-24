import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen } from '@testing-library/svelte';
import { makeRun, makeRunDetails } from '../test/fixtures';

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

describe('RunView propiedades nuevas', () => {
  it('usa projectName en la cabecera y avisa con onRunChanged solo cuando cambia la fase o working', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:09:00Z'));
    const working = makeRunDetails({
      run: makeRun({
        id: 'r1',
        request: 'Petición visible',
        createdAt: '2026-12-24T10:00:00Z',
        phase: { name: 'preparing' },
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    const drafting = makeRunDetails({
      run: makeRun({
        id: 'r1',
        request: 'Petición visible',
        createdAt: '2026-12-24T10:00:00Z',
        phase: { name: 'drafting' },
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    const paused = makeRunDetails({
      run: drafting.run,
      working: false,
      workingSince: null,
    });
    getRunMock
      .mockResolvedValueOnce(working)
      .mockResolvedValueOnce(working)
      .mockResolvedValueOnce(drafting)
      .mockResolvedValue(paused);
    const onRunChanged = vi.fn();

    const { container } = render(RunView, {
      runId: 'r1',
      projectName: 'Tienda',
      onRunChanged,
      onBack: vi.fn(),
      onOpenProjectSettings: vi.fn(),
    });
    await flushMicrotasks();

    expect(
      screen.getByRole('heading', { level: 1, name: 'Petición visible' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Cambio en Tienda, pedido hace 9 minutos'),
    ).toBeInTheDocument();
    expect(container.querySelector('section.run-view')).not.toBeNull();
    expect(onRunChanged).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(onRunChanged).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(onRunChanged).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(4);
    expect(onRunChanged).toHaveBeenCalledTimes(2);
  });

  it('muestra Volver a <proyecto> para la barra lateral oculta', async () => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    const onBack = vi.fn();
    render(RunView, {
      runId: 'r1',
      projectName: 'Ariadna',
      onBack,
    });
    expect(
      await screen.findByRole('button', { name: 'Volver a Ariadna' }),
    ).toBeInTheDocument();
  });
});
