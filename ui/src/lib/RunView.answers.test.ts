import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { makeRun, makeRunDetails } from '../test/fixtures';
import type { ApprovalView, Change, Run } from './api';
import { getRunDraft, setRunDraft } from './drafts';

const { getRunMock, runEventsMock, decideRunMock, approvalViewMock } =
  vi.hoisted(() => ({
    getRunMock: vi.fn(),
    runEventsMock: vi.fn(),
    decideRunMock: vi.fn(),
    approvalViewMock: vi.fn(),
  }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    getRun: getRunMock,
    runEvents: runEventsMock,
    decideRun: decideRunMock,
    approvalView: approvalViewMock,
  };
});

import RunView from './RunView.svelte';

function makeChange(questions: string[]): Change {
  return {
    id: 'cambio-1',
    title: 'Propuesta',
    skipSpecs: false,
    openQuestions: questions,
    tasks: [],
  };
}

function makeSpecView(run: Run): ApprovalView {
  return {
    run,
    tree: 'arbol',
    documents: [{ path: 'proposal.md', content: 'Propuesta.' }],
    patch: null,
  };
}

function awaitingRun(
  questions: string[] = ['¿Qué países?'],
  overrides: Partial<Run> = {},
): Run {
  return makeRun({
    id: 'r1',
    phase: { name: 'awaitingSpec' },
    change: makeChange(questions),
    ...overrides,
  });
}

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  decideRunMock.mockReset();
  approvalViewMock.mockReset();
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
  decideRunMock.mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe('RunView: respuestas a las dudas', () => {
  it('conserva la respuesta al refrescar la ejecución mientras se espera la propuesta', async () => {
    vi.useFakeTimers();
    const run = awaitingRun();
    getRunMock.mockImplementation(() =>
      Promise.resolve(
        makeRunDetails({
          run: JSON.parse(JSON.stringify(run)) as Run,
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      ),
    );
    approvalViewMock.mockResolvedValue(makeSpecView(run));
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    render(RunView, { runId: 'r1', projectName: 'Ariadna' });
    await flushMicrotasks();
    await flushMicrotasks();

    const box = screen.getByRole('textbox', {
      name: 'Tu respuesta a la duda 1',
    });
    await user.type(box, 'UE');
    expect(box).toHaveValue('UE');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock.mock.calls.length).toBeGreaterThanOrEqual(2);
    expect(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('UE');
    expect(getRunDraft('r1', 'answers:spec')).toContain('UE');
  });

  it('no pasa las respuestas de una ejecución a otra y las recupera al volver', async () => {
    const user = userEvent.setup();
    const first = awaitingRun(['¿Qué países?'], {
      id: 'r1',
      change: { ...makeChange(['¿Qué países?']), title: 'Propuesta uno' },
    });
    const second = awaitingRun(['¿Qué países?'], {
      id: 'r2',
      change: { ...makeChange(['¿Qué países?']), title: 'Propuesta dos' },
    });
    getRunMock.mockImplementation((id: string) =>
      Promise.resolve(
        makeRunDetails({ run: id === 'r1' ? first : second, working: false }),
      ),
    );
    approvalViewMock.mockImplementation((id: string) =>
      Promise.resolve(makeSpecView(id === 'r1' ? first : second)),
    );

    const view = render(RunView, { runId: 'r1', projectName: 'Ariadna' });
    expect(
      await screen.findByRole('heading', { name: 'Propuesta uno' }),
    ).toBeInTheDocument();
    const box = screen.getByRole('textbox', {
      name: 'Tu respuesta a la duda 1',
    });
    await user.type(box, 'UE');
    expect(getRunDraft('r1', 'answers:spec')).toContain('UE');

    await view.rerender({ runId: 'r2', projectName: 'Ariadna' });
    expect(
      await screen.findByRole('heading', { name: 'Propuesta dos' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('');
    expect(getRunDraft('r2', 'answers:spec')).toBe('');

    await view.rerender({ runId: 'r1', projectName: 'Ariadna' });
    expect(
      await screen.findByRole('heading', { name: 'Propuesta uno' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('UE');
  });

  it('conserva las respuestas al desmontar y si el envío falla, y las borra si va bien', async () => {
    const user = userEvent.setup();
    const run = awaitingRun();
    getRunMock.mockResolvedValue(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValue(makeSpecView(run));

    const first = render(RunView, { runId: 'r1', projectName: 'Ariadna' });
    expect(
      await screen.findByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toBeInTheDocument();
    await user.type(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
      'UE',
    );
    first.unmount();
    expect(getRunDraft('r1', 'answers:spec')).toContain('UE');

    const second = render(RunView, { runId: 'r1', projectName: 'Ariadna' });
    expect(
      await screen.findByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('UE');

    decideRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'No se pudo enviar.',
    });
    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo enviar.',
    );
    expect(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('UE');
    expect(getRunDraft('r1', 'answers:spec')).toContain('UE');
    expect(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    ).toBeInTheDocument();

    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
          change: makeChange([]),
        }),
        working: false,
      }),
    );
    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenLastCalledWith('r1', {
        kind: 'requestChanges',
        tree: 'arbol',
        comment:
          'Respuestas a tus dudas:\n- Duda: ¿Qué países?\n  Respuesta: UE',
        scope: 'spec',
      }),
    );
    await waitFor(() => expect(getRunDraft('r1', 'answers:spec')).toBe(''));
    second.unmount();
  });

  it('al rehacer la propuesta con dudas distintas no hereda respuestas y tolera un borrador ilegible', async () => {
    const user = userEvent.setup();
    const first = awaitingRun(['¿Países?'], {
      change: { ...makeChange(['¿Países?']), title: 'Propuesta uno' },
    });
    const second = awaitingRun(['¿Importe?'], {
      change: { ...makeChange(['¿Importe?']), title: 'Propuesta dos' },
    });
    setRunDraft('r1', 'answers:spec', '{roto');
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run: first, working: false }))
      .mockResolvedValue(makeRunDetails({ run: second, working: false }));
    approvalViewMock
      .mockResolvedValueOnce(makeSpecView(first))
      .mockResolvedValue(makeSpecView(second));

    render(RunView, { runId: 'r1', projectName: 'Ariadna' });
    const firstBox = await screen.findByRole('textbox', {
      name: 'Tu respuesta a la duda 1',
    });
    expect(firstBox).toHaveValue('');
    await user.type(firstBox, 'ES');
    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );

    expect(
      await screen.findByRole('heading', { name: 'Propuesta dos' }),
    ).toBeInTheDocument();
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'requestChanges',
      tree: 'arbol',
      comment: 'Respuestas a tus dudas:\n- Duda: ¿Países?\n  Respuesta: ES',
      scope: 'spec',
    });
    expect(
      screen.getByRole('textbox', { name: 'Tu respuesta a la duda 1' }),
    ).toHaveValue('');
    expect(getRunDraft('r1', 'answers:spec')).toBe('');
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
  });
});
