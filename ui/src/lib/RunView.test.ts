import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import {
  makeConfig,
  makeRun,
  makeRunDetails,
  defaultModels,
} from '../test/fixtures';
import type {
  ApprovalView,
  Change,
  Run,
  RunDetails,
  RunEvent,
} from './api';

const {
  getRunMock,
  runEventsMock,
  approvalViewMock,
  resumeRunMock,
  pauseRunMock,
  decideRunMock,
  retryRunMock,
  reviseRunMock,
  discardRunMock,
} = vi.hoisted(() => ({
  getRunMock: vi.fn(),
  runEventsMock: vi.fn(),
  approvalViewMock: vi.fn(),
  resumeRunMock: vi.fn(),
  pauseRunMock: vi.fn(),
  decideRunMock: vi.fn(),
  retryRunMock: vi.fn(),
  reviseRunMock: vi.fn(),
  discardRunMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    getRun: getRunMock,
    runEvents: runEventsMock,
    approvalView: approvalViewMock,
    resumeRun: resumeRunMock,
    pauseRun: pauseRunMock,
    decideRun: decideRunMock,
    retryRun: retryRunMock,
    reviseRun: reviseRunMock,
    discardRun: discardRunMock,
  };
});

import RunView from './RunView.svelte';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

function makeChange(tasks = 3): Change {
  return {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: ['¿Desde qué importe?'],
    tasks: Array.from({ length: tasks }, (_, index) => ({
      title: `Tarea ${index + 1}`,
      instructions: `Instrucciones de la tarea ${index + 1}`,
      files: [`src/t${index + 1}.ts`],
      commit: null,
      lastFailure: null,
    })),
  };
}

function makeSpecView(overrides: Omit<Partial<ApprovalView>, 'run'> & { run?: Partial<Run> } = {}): ApprovalView {
  const run = makeRun({
    id: 'r1',
    phase: { name: 'awaitingSpec' },
    change: makeChange(1),
    specReviews: [],
    ...overrides.run,
  });
  const { run: _ignoredRun, tree, documents, patch, ...rest } = overrides;
  return {
    run,
    tree: tree ?? 'arbol-spec',
    documents: documents ?? [
      { path: 'proposal.md', content: 'Documento de la propuesta.' },
    ],
    patch: patch === undefined ? null : patch,
    ...rest,
  };
}

function makeResultView(
  overrides: Omit<Partial<ApprovalView>, 'run'> & { run?: Partial<Run> } = {},
): ApprovalView {
  const run = makeRun({
    id: 'r1',
    phase: { name: 'awaitingResult' },
    change: makeChange(1),
    result: {
      files: [
        {
          path: 'src/envio.ts',
          status: 'modified',
          oldPath: null,
          onlyAdditions: false,
          binary: false,
        },
      ],
      modifiedTests: [],
      extendedTests: [],
      checks: [
        {
          name: 'tests',
          passed: true,
          failedBefore: false,
          outputTail: '',
          durationMs: 10,
        },
      ],
    },
    diffReviews: [],
    ...overrides.run,
  });
  const { run: _ignoredRun, tree, documents, patch, ...rest } = overrides;
  return {
    run,
    tree: tree ?? 'arbol-result',
    documents: documents ?? [],
    patch:
      patch === undefined
        ? [
            'diff --git a/src/envio.ts b/src/envio.ts',
            '--- a/src/envio.ts',
            '+++ b/src/envio.ts',
            '@@ -1 +1 @@',
            '-viejo',
            '+nuevo',
            '',
          ].join('\n')
        : patch,
    ...rest,
  };
}

function renderRun(
  options: {
    runId?: string;
    onBack?: () => void;
    onOpenProjectSettings?: () => void;
  } = {},
) {
  return render(RunView, {
    runId: options.runId ?? 'r1',
    onBack: options.onBack,
    onOpenProjectSettings: options.onOpenProjectSettings,
  });
}

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  approvalViewMock.mockReset();
  resumeRunMock.mockReset();
  pauseRunMock.mockReset();
  decideRunMock.mockReset();
  retryRunMock.mockReset();
  reviseRunMock.mockReset();
  discardRunMock.mockReset();

  runEventsMock.mockResolvedValue({ events: [], total: 0 });
  resumeRunMock.mockResolvedValue(undefined);
  pauseRunMock.mockResolvedValue(undefined);
  decideRunMock.mockResolvedValue(undefined);
  retryRunMock.mockResolvedValue(undefined);
  reviseRunMock.mockResolvedValue(undefined);
  discardRunMock.mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('RunView: situaciones de la ejecución', () => {
  it('trabajando: pasos con aria-current, tarea, intento, función, modelo, tiempo y nota de pausa', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    const run = makeRun({
      id: 'r1',
      phase: { name: 'implementing', task: 1, attempt: 2 },
      change: makeChange(3),
    });
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run,
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );

    const view = renderRun();
    await flushMicrotasks();
    expect(screen.getByText('Trabajando')).toBeInTheDocument();

    const steps = screen.getAllByRole('listitem').filter((item) =>
      item.hasAttribute('aria-current'),
    );
    expect(steps).toHaveLength(1);
    expect(steps[0]).toHaveTextContent('Implementar');
    expect(steps[0]).toHaveAttribute('aria-current', 'step');
    expect(screen.getByText(/Tarea 2 de 3/)).toBeInTheDocument();
    expect(screen.getByText(/Intento 2/)).toBeInTheDocument();
    expect(
      screen.getByText('opencode-go/deepseek-v4.1-flash'),
    ).toBeInTheDocument();
    expect(screen.getByText(/Función: Implementar/)).toBeInTheDocument();

    const elapsed = screen.getByText(/Tiempo trabajando:/);
    expect(elapsed).toHaveAttribute('aria-live', 'off');
    expect(elapsed).toHaveTextContent('5 s');
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(elapsed).toHaveTextContent('6 s');

    expect(
      screen.getByText(
        'Se conservan las tareas terminadas; el paso actual empezará de nuevo',
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Pausar' })).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Descartar' }),
    ).not.toBeInTheDocument();
    view.unmount();
  });

  it('no muestra «Tarea n de m» ni intento cuando no corresponde', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' } }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    expect(await screen.findByText('Trabajando')).toBeInTheDocument();
    expect(screen.getByText('claude-opus-5-6')).toBeInTheDocument();
    expect(screen.getByText(/Función: Redactar/)).toBeInTheDocument();
    expect(screen.queryByText(/Tarea /)).not.toBeInTheDocument();
    expect(screen.queryByText(/Intento /)).not.toBeInTheDocument();
  });

  it('en la tarea de reproducción muestra Reproducir el bug y el intento', async () => {
    const change = makeChange(3);
    change.tasks[0] = {
      ...change.tasks[0],
      title: 'Reproducir el bug',
      reproduces: ['tests'],
    };
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'implementing', task: 0, attempt: 2 },
          change,
        }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    expect(
      await screen.findByText(
        /Paso: Implementar · Tarea 1 de 3: Reproducir el bug/,
      ),
    ).toBeInTheDocument();
    expect(screen.getByText(/Intento 2/)).toBeInTheDocument();
  });

  it('Pausar pasa a Pausando… hasta que pauseRun termina y luego refresca a En pausa', async () => {
    const pending = deferred<void>();
    pauseRunMock.mockReturnValueOnce(pending.promise);
    const working = makeRunDetails({
      run: makeRun({
        phase: { name: 'implementing', task: 0, attempt: 1 },
        change: makeChange(2),
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    const paused = makeRunDetails({
      run: working.run,
      working: false,
      workingSince: null,
    });
    getRunMock.mockResolvedValueOnce(working).mockResolvedValue(paused);

    renderRun();
    const pauseButton = await screen.findByRole('button', { name: 'Pausar' });
    fireEvent.click(pauseButton);
    await flushMicrotasks();

    expect(pauseRunMock).toHaveBeenCalledWith('r1');
    const pausing = screen.getByRole('button', { name: 'Pausando…' });
    expect(pausing).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(await screen.findByText('En pausa')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Continuar' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Descartar' })).toBeInTheDocument();
    expect(getRunMock.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it('fase de trabajo en pausa: muestra En pausa, el último error y Continuar reintenta aunque la primera respuesta diga working false', async () => {
    vi.useFakeTimers();
    const paused = makeRunDetails({
      run: makeRun({
        phase: { name: 'reviewingDiff' },
        change: makeChange(1),
      }),
      working: false,
      lastError: 'La comprobación falló.',
    });
    const stillPaused = makeRunDetails({
      run: paused.run,
      working: false,
    });
    const working = makeRunDetails({
      run: paused.run,
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    getRunMock
      .mockResolvedValueOnce(paused)
      .mockResolvedValueOnce(stillPaused)
      .mockResolvedValue(working);

    const view = renderRun();
    await flushMicrotasks();
    expect(screen.getByText('En pausa')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent(
      'La comprobación falló.',
    );

    fireEvent.click(screen.getByRole('button', { name: 'Continuar' }));
    await flushMicrotasks();
    expect(resumeRunMock).toHaveBeenCalledWith('r1');
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.getByText('En pausa')).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Trabajando')).toBeInTheDocument();
    view.unmount();
  });

  it('si falla Continuar muestra el error y no cambia de fase', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: makeRun({ phase: { name: 'preparing' } }) }),
    );
    resumeRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Ya está trabajando.',
    });
    renderRun();
    await screen.findByText('En pausa');
    fireEvent.click(screen.getByRole('button', { name: 'Continuar' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Ya está trabajando.',
    );
  });

  it('Descartar pide confirmación, explica que se borra el trabajo no entregado y refresca a Descartada', async () => {
    const user = userEvent.setup();
    const paused = makeRunDetails({
      run: makeRun({ phase: { name: 'preparing' } }),
      working: false,
    });
    getRunMock
      .mockResolvedValueOnce(paused)
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'discarded' } }),
          working: false,
        }),
      );
    renderRun();
    await screen.findByText('En pausa');

    await user.click(screen.getByRole('button', { name: 'Descartar' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent('Se borra el trabajo no entregado');
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(discardRunMock).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Descartar' }));
    const secondDialog = await screen.findByRole('dialog');
    await user.click(
      within(secondDialog).getByRole('button', { name: 'Descartar' }),
    );
    await waitFor(() => expect(discardRunMock).toHaveBeenCalledWith('r1'));
    expect(
      await screen.findByText('La ejecución está descartada.'),
    ).toBeInTheDocument();
    expect(screen.getByText('Descartada')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Descartar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Copiar' })).not.toBeInTheDocument();
  });

  it('muestra en discarded el aviso y ninguna acción', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'discarded' } }),
        working: false,
      }),
    );
    renderRun();
    expect(
      await screen.findByText('La ejecución está descartada.'),
    ).toBeInTheDocument();
    expect(screen.getByText('Descartada')).toBeInTheDocument();
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
  });
});

describe('RunView: aprobaciones', () => {
  it('awaitingSpec pinta con la ApprovalView (su run y su tree) y desactiva botones mientras envía', async () => {
    const getRunRun = makeRun({
      id: 'r1',
      request: 'Petición desde getRun',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: getRunRun, working: false }),
    );
    const view = makeSpecView({
      run: { request: 'Petición desde la vista', change: makeChange(1), id: 'r1' },
      tree: 'arbol-vista',
    });
    approvalViewMock.mockResolvedValueOnce(view);
    const pending = deferred<void>();
    decideRunMock.mockReturnValueOnce(pending.promise);
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'drafting' },
          change: makeChange(1),
        }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );

    renderRun();
    expect(
      await screen.findByText('Petición desde la vista'),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Petición desde getRun'),
    ).not.toBeInTheDocument();
    expect(await screen.findByText('Documento de la propuesta.')).toBeInTheDocument();
    expect(approvalViewMock).toHaveBeenCalledWith('r1');

    const approve = screen.getByRole('button', { name: 'Aprobar' });
    fireEvent.click(approve);
    await flushMicrotasks();
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'approve',
      tree: 'arbol-vista',
    });
    expect(approve).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Pedir cambios' })).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(await screen.findByText('Trabajando')).toBeInTheDocument();
  });

  it('stale recarga la vista, avisa de que ha cambiado y no aprueba nada solo', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'awaitingSpec' },
          change: makeChange(1),
        }),
        working: false,
      }),
    );
    const first = makeSpecView({
      tree: 'arbol-viejo',
      run: {
        id: 'r1',
        phase: { name: 'awaitingSpec' },
        change: { ...makeChange(1), title: 'Propuesta vieja' },
      },
    });
    const second = makeSpecView({
      tree: 'arbol-nuevo',
      run: {
        id: 'r1',
        phase: { name: 'awaitingSpec' },
        change: { ...makeChange(1), title: 'Propuesta nueva' },
      },
    });
    approvalViewMock
      .mockResolvedValueOnce(first)
      .mockResolvedValueOnce(second);
    decideRunMock
      .mockRejectedValueOnce({ code: 'stale', message: 'Cambió la propuesta.' })
      .mockResolvedValueOnce(undefined);
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );

    renderRun();
    expect(await screen.findByText('Propuesta vieja')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar' }));
    await flushMicrotasks();
    await waitFor(() => expect(approvalViewMock).toHaveBeenCalledTimes(2));
    expect(await screen.findByText('Propuesta nueva')).toBeInTheDocument();
    expect(screen.getByText(/ha cambiado/)).toBeInTheDocument();
    expect(decideRunMock).toHaveBeenCalledTimes(1);
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'approve',
      tree: 'arbol-viejo',
    });

    const newApprove = await screen.findByRole('button', { name: 'Aprobar' });
    expect(newApprove).not.toBeDisabled();
    fireEvent.click(newApprove);
    await flushMicrotasks();
    expect(decideRunMock).toHaveBeenCalledTimes(2);
    expect(decideRunMock).toHaveBeenLastCalledWith('r1', {
      kind: 'approve',
      tree: 'arbol-nuevo',
    });
  });

  it('stale que no se puede recargar quita el botón de aprobar y deja Reintentar', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
        working: false,
      }),
    );
    approvalViewMock
      .mockResolvedValueOnce(makeSpecView())
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se pudo recargar la propuesta.',
      });
    decideRunMock.mockRejectedValueOnce({
      code: 'stale',
      message: 'Cambió.',
    });

    renderRun();
    await screen.findByText('Documento de la propuesta.');
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar' }));
    expect(
      await screen.findByText('No se pudo recargar la propuesta.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Aprobar' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeInTheDocument();
  });

  it('si la vista de aprobación no se puede cargar no hay botón de aprobar y sí Reintentar', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
        working: false,
      }),
    );
    approvalViewMock
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se pudo cargar la propuesta.',
      })
      .mockResolvedValueOnce(makeSpecView());

    renderRun();
    expect(
      await screen.findByText('No se pudo cargar la propuesta.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Aprobar' })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(await screen.findByRole('button', { name: 'Aprobar' })).toBeInTheDocument();
    expect(approvalViewMock).toHaveBeenCalledTimes(2);
  });

  it('un error al aprobar se muestra y conserva la vista', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    decideRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Otra acción está en marcha.',
    });

    renderRun();
    await screen.findByText('Documento de la propuesta.');
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Otra acción está en marcha.',
    );
    expect(screen.getByText('Documento de la propuesta.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Aprobar' })).not.toBeDisabled();
  });

  it('awaitingResult aprueba con su árbol y los comentarios se envían con su alcance', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingResult' } }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValue(makeResultView());

    const first = renderRun();
    await screen.findByRole('button', { name: 'Aprobar y crear la rama' });
    expect(
      screen.getByText(/No se hace push ni merge ni cambia la rama activa/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Aprobar y crear la rama' }),
    );
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenCalledWith('r1', {
        kind: 'approve',
        tree: 'arbol-result',
      }),
    );
    first.unmount();

    decideRunMock.mockClear();
    approvalViewMock.mockReset();
    approvalViewMock.mockResolvedValue(makeResultView());
    const second = renderRun();
    await screen.findByRole('button', { name: 'Ajustar el código' });
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Renombra la variable',
    );
    await user.click(screen.getByRole('button', { name: 'Ajustar el código' }));
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenCalledWith('r1', {
        kind: 'requestChanges',
        tree: 'arbol-result',
        comment: 'Renombra la variable',
        scope: 'code',
      }),
    );
    second.unmount();

    decideRunMock.mockClear();
    approvalViewMock.mockReset();
    approvalViewMock.mockResolvedValue(makeResultView());
    renderRun();
    await screen.findByRole('button', { name: 'Cambiar lo especificado' });
    await user.type(
      screen.getByLabelText('Comentario para cambiar lo especificado'),
      'Cambia el alcance',
    );
    await user.click(
      screen.getByRole('button', { name: 'Cambiar lo especificado' }),
    );
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenCalledWith('r1', {
        kind: 'requestChanges',
        tree: 'arbol-result',
        comment: 'Cambia el alcance',
        scope: 'spec',
      }),
    );
  });

  it('awaitingResult actualiza la vista con el run de la ApprovalView y muestra su diff', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Petición getRun',
          phase: { name: 'awaitingResult' },
        }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(
      makeResultView({
        run: {
          id: 'r1',
          request: 'Petición vista resultado',
          phase: { name: 'awaitingResult' },
        },
      }),
    );

    renderRun();
    expect(
      await screen.findByText('Petición vista resultado'),
    ).toBeInTheDocument();
    expect(screen.queryByText('Petición getRun')).not.toBeInTheDocument();
    expect(screen.getByText('-viejo')).toBeInTheDocument();
    expect(screen.getByText('+nuevo')).toBeInTheDocument();
  });

  it('tras una decisión vuelve a consultar aunque la primera respuesta diga working false', async () => {
    vi.useFakeTimers();
    getRunMock
      .mockResolvedValueOnce(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
          working: false,
        }),
      )
      .mockResolvedValueOnce(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
          working: false,
        }),
      )
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    const view = renderRun();
    await flushMicrotasks();
    expect(await screen.findByRole('button', { name: 'Aprobar' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar' }));
    await flushMicrotasks();
    expect(decideRunMock).toHaveBeenCalledTimes(1);
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.getByText('En pausa')).toBeInTheDocument();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Trabajando')).toBeInTheDocument();
    view.unmount();
  });

  it('el aviso de comprobaciones que ya fallaban abre la configuración del proyecto', async () => {
    const user = userEvent.setup();
    const baseline = [
      {
        name: 'lint',
        passed: false,
        failedBefore: false,
        outputTail: 'sh: lint: command not found',
        durationMs: 5,
      },
    ];
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'awaitingSpec' },
          change: makeChange(1),
          baseline,
        }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(
      makeSpecView({ run: { baseline } }),
    );
    const onOpenProjectSettings = vi.fn();
    renderRun({ onOpenProjectSettings });

    expect(
      await screen.findByText(/Estas comprobaciones ya fallaban antes de empezar/),
    ).toBeInTheDocument();
    expect(screen.getByText('lint')).toBeInTheDocument();
    expect(screen.getByText('sh: lint: command not found')).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Abrir configuración del proyecto' }),
    );
    expect(onOpenProjectSettings).toHaveBeenCalledTimes(1);
  });

  it('tolera una ejecución antigua sin los campos nuevos', async () => {
    const oldRun = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: oldRun, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: oldRun }));

    renderRun();
    expect(
      await screen.findByText('Documento de la propuesta.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Diagnóstico' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Reproducción' }),
    ).not.toBeInTheDocument();
  });

  it('si falla el envío de un comentario muestra el error y conserva el borrador', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    decideRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'No se pudo enviar el comentario.',
    });
    renderRun();
    await screen.findByText('Documento de la propuesta.');
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, 'Cambia la pregunta');
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo enviar el comentario.',
    );
    expect(textarea).toHaveValue('Cambia la pregunta');
    expect(screen.getByText('Documento de la propuesta.')).toBeInTheDocument();
  });
});

describe('RunView: ayuda', () => {
  function helpDetails(options: {
    resumePhase?: Run['help'] extends infer H
      ? H extends { resumePhase: infer P }
        ? P
        : never
      : never;
    models?: Run['models'];
  } = {}): RunDetails {
    return makeRunDetails({
      run: makeRun({
        id: 'r1',
        phase: { name: 'needsHelp' },
        models: options.models ?? defaultModels(),
        help: {
          reason: 'El modelo no está disponible.',
          detail: 'Detalle completo\nde la ayuda.',
          resumePhase: options.resumePhase ?? {
            name: 'implementing',
            task: 0,
            attempt: 1,
          },
        },
      }),
      working: false,
    });
  }

  it('lo que se pide al usuario va antes que los sucesos; al trabajar, después', async () => {
    vi.useFakeTimers();
    runEventsMock.mockResolvedValue({
      events: [{ at: '1', kind: 'info', message: 'Evento 1' }],
      total: 1,
    });
    const isBefore = (first: HTMLElement, second: HTMLElement) =>
      (first.compareDocumentPosition(second) &
        Node.DOCUMENT_POSITION_FOLLOWING) !==
      0;

    getRunMock.mockResolvedValue(helpDetails());
    const help = renderRun();
    await flushMicrotasks();
    expect(
      isBefore(
        screen.getByRole('button', { name: 'Reintentar' }),
        screen.getByRole('region', { name: 'Sucesos' }),
      ),
    ).toBe(true);
    help.unmount();

    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' } }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    await flushMicrotasks();
    expect(
      isBefore(
        screen.getByRole('region', { name: 'Sucesos' }),
        screen.getByRole('region', { name: 'Acciones' }),
      ),
    ).toBe(true);
  });

  it('muestra motivo y detalle, y reintenta con null si no cambian los modelos', async () => {
    vi.useFakeTimers();
    getRunMock
      .mockResolvedValueOnce(helpDetails())
      .mockResolvedValueOnce(helpDetails())
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    const view = renderRun();
    await flushMicrotasks();
    expect(screen.getByText('El modelo no está disponible.')).toBeInTheDocument();
    const current = screen
      .getAllByRole('listitem')
      .find((item) => item.hasAttribute('aria-current'));
    expect(current).toHaveTextContent('Implementar');
    expect(current).toHaveAttribute('aria-current', 'step');
    expect(screen.getByText(/Detalle completo/).textContent).toContain(
      'de la ayuda.',
    );

    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));
    await flushMicrotasks();
    expect(retryRunMock).toHaveBeenCalledWith('r1', null);
    expect(getRunMock).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Trabajando')).toBeInTheDocument();
    view.unmount();
  });

  it('envía los modelos cambiados y muestra los errores fields junto a su campo', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValue(helpDetails());
    retryRunMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los modelos.',
      fields: {
        'models.implementer': 'Escribe un modelo válido.',
      },
    });
    renderRun();
    await screen.findByText('El modelo no está disponible.');

    const model = screen.getByLabelText('Modelo para implementar');
    await user.clear(model);
    await user.type(model, 'otro-modelo');
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    await waitFor(() =>
      expect(retryRunMock).toHaveBeenCalledWith('r1', {
        drafter: { cli: 'claude', model: 'claude-opus-5-6' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: { cli: 'opencode', model: 'otro-modelo' },
      }),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los modelos.',
    );
    const error = screen.getByText('Escribe un modelo válido.');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', error.id);
    expect(model).toHaveValue('otro-modelo');
  });

  it('Corregir la propuesta envía el comentario, desactiva ambos botones y vuelve a consultar', async () => {
    const user = userEvent.setup();
    const pending = deferred<void>();
    reviseRunMock.mockReturnValueOnce(pending.promise);
    getRunMock
      .mockResolvedValueOnce(helpDetails())
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    renderRun();
    await screen.findByText('El modelo no está disponible.');

    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Revisa el diagnóstico');
    const revise = screen.getByRole('button', {
      name: 'Corregir la propuesta',
    });
    const retry = screen.getByRole('button', { name: 'Reintentar' });
    await user.click(revise);
    await flushMicrotasks();

    expect(reviseRunMock).toHaveBeenCalledWith('r1', 'Revisa el diagnóstico');
    expect(revise).toBeDisabled();
    expect(retry).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(await screen.findByText('Trabajando')).toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledTimes(2);
  });

  it('si falla Corregir la propuesta muestra el error y conserva el comentario', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValue(helpDetails());
    reviseRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'No se pudo corregir la propuesta.',
    });
    renderRun();
    await screen.findByText('El modelo no está disponible.');

    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Cambia el test');
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo corregir la propuesta.',
    );
    expect(textarea).toHaveValue('Cambia el test');
    expect(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Reintentar' }),
    ).not.toBeDisabled();
  });

  it('no ofrece Corregir la propuesta si la ayuda no viene de implementar', async () => {
    getRunMock.mockResolvedValueOnce(
      helpDetails({ resumePhase: { name: 'preparing' } }),
    );
    renderRun();
    await screen.findByText('El modelo no está disponible.');
    expect(
      screen.queryByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeInTheDocument();
  });

  it('una respuesta tardía de Corregir la propuesta no afecta a otra ejecución', async () => {
    const user = userEvent.setup();
    const pending = deferred<void>();
    reviseRunMock.mockReturnValueOnce(pending.promise);
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') return Promise.resolve(helpDetails());
      return Promise.resolve(
        makeRunDetails({
          run: makeRun({
            id: 'r2',
            phase: { name: 'needsHelp' },
            help: {
              reason: 'Otra ayuda.',
              detail: 'Detalle de r2',
              resumePhase: { name: 'implementing', task: 0, attempt: 1 },
            },
          }),
          working: false,
        }),
      );
    });
    const view = renderRun({ runId: 'r1' });
    await screen.findByText('El modelo no está disponible.');

    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Comentario de r1');
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    await view.rerender({ runId: 'r2' });
    expect(await screen.findByText('Otra ayuda.')).toBeInTheDocument();
    const textarea2 = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    expect(textarea2).toHaveValue('');

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(textarea2).toHaveValue('');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('si falló la preparación avisa de la configuración actual y el botón la abre', async () => {
    getRunMock.mockResolvedValueOnce(
      helpDetails({ resumePhase: { name: 'preparing' } }),
    );
    const onOpenProjectSettings = vi.fn();
    renderRun({ onOpenProjectSettings });
    expect(
      await screen.findByText('Se usará la configuración actual del proyecto'),
    ).toBeInTheDocument();
    const current = screen
      .getAllByRole('listitem')
      .find((item) => item.hasAttribute('aria-current'));
    expect(current).toHaveTextContent('Preparar');
    fireEvent.click(
      screen.getByRole('button', { name: /configuración del proyecto/i }),
    );
    expect(onOpenProjectSettings).toHaveBeenCalledTimes(1);
  });
});

describe('RunView: entrega', () => {
  function deliveredRun(
    overrides: Partial<Run> = {},
  ): Run {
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
          usage: { costUsd: 0.0123, inputTokens: 100, outputTokens: null },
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

  it('muestra rama, órdenes entrecomilladas, qué cambió y uso con desconocido y total', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: deliveredRun(), working: false }),
    );
    renderRun();
    expect(await screen.findByText('Entrega')).toBeInTheDocument();
    expect(screen.getByText('harness/r1')).toBeInTheDocument();
    expect(
      screen.getByText(/rama activa y los archivos del repositorio no han cambiado/),
    ).toBeInTheDocument();
    expect(screen.getByText(/No se hace push ni merge/)).toBeInTheDocument();

    const commands = document.querySelector('pre.commands') as HTMLElement;
    expect(commands.textContent).toContain(
      "git -C '/tmp/mi proyecto'\\''s' switch harness/r1",
    );
    expect(commands.textContent).toContain(
      "git -C '/tmp/mi proyecto'\\''s' log --oneline main..harness/r1",
    );
    expect(commands.textContent).toContain(
      "git -C '/tmp/mi proyecto'\\''s' diff main...harness/r1",
    );

    expect(screen.getByText(/src\/envio\.ts/)).toBeInTheDocument();
    expect(screen.getByText(/viejo\.ts → nuevo\.ts/)).toBeInTheDocument();
    expect(screen.getByText(/entrada 100, salida desconocido/)).toBeInTheDocument();
    expect(screen.getByText(/Coste: 0\.0123 USD/)).toBeInTheDocument();
    expect((document.body.textContent ?? '').match(/desconocido/g)?.length).toBeGreaterThanOrEqual(3);
    expect(
      screen.getByText('Coste total: 0.0123 USD (1 llamada sin coste informado)'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Descartar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Pausar' })).not.toBeInTheDocument();
  });

  it('en la entrega muestra la evidencia de reproducción', async () => {
    const run = deliveredRun({
      kind: 'bug',
      change: {
        id: 'cambio-1',
        title: 'Arreglar el envío',
        skipSpecs: false,
        openQuestions: [],
        tasks: [],
      },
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
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    renderRun();

    expect(
      await screen.findByRole('heading', { name: 'Reproducción' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Antes del arreglo fallaba «tests»:'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('fallo anterior: esperaba 5 y llegó 0'),
    ).toBeInTheDocument();
    expect(screen.getByText(/Ahora: Correcta/)).toBeInTheDocument();
  });

  it('en la entrega destaca si el test cambió tras la reproducción', async () => {
    const run = deliveredRun({
      kind: 'bug',
      reproduction: {
        checks: [
          {
            name: 'tests',
            passed: false,
            failedBefore: false,
            outputTail: 'fallo anterior',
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
        checks: [],
        reproductionChanged: true,
      },
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    renderRun();

    expect(
      await screen.findByText(
        'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
      ),
    ).toBeInTheDocument();
  });

  it('copia las órdenes y avisa del éxito o del fallo del portapapeles', async () => {
    const user = userEvent.setup();
    const writeText = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('sin permiso'));
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: deliveredRun(), working: false }),
    );
    renderRun();
    await screen.findByText('Entrega');

    await user.click(screen.getByRole('button', { name: 'Copiar' }));
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(await screen.findByText('Órdenes copiadas.')).toBeInTheDocument();
    expect(writeText.mock.calls[0][0]).toContain('git -C');

    await user.click(screen.getByRole('button', { name: 'Copiar' }));
    expect(
      await screen.findByText(/No se pudieron copiar las órdenes/),
    ).toBeInTheDocument();
    expect(document.querySelector('pre.commands')?.textContent).toContain('git -C');
  });
});

describe('RunView: consultas y sucesos', () => {
  it('consulta cada segundo sin solaparse, pide sucesos al terminar y limpia temporizadores al desmontar', async () => {
    vi.useFakeTimers();
    const working = makeRunDetails({
      run: makeRun({
        phase: { name: 'implementing', task: 0, attempt: 1 },
        change: makeChange(1),
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    getRunMock.mockResolvedValue(working);
    const pendingEvents = deferred<{ events: RunEvent[]; total: number }>();
    runEventsMock
      .mockResolvedValueOnce({ events: [], total: 0 })
      .mockReturnValueOnce(pendingEvents.promise);

    const view = renderRun();
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(1);
    expect(runEventsMock).toHaveBeenCalledTimes(1);
    expect(runEventsMock).toHaveBeenCalledWith('r1', 0);

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(runEventsMock).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(5000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(runEventsMock).toHaveBeenCalledTimes(2);

    pendingEvents.resolve({ events: [], total: 0 });
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);

    view.unmount();
    await vi.advanceTimersByTimeAsync(9000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(runEventsMock).toHaveBeenCalledTimes(3);
  });

  it('cuando working pasa a falso pide los sucesos una vez más y los añade por posición', async () => {
    vi.useFakeTimers();
    const working = makeRunDetails({
      run: makeRun({
        phase: { name: 'reviewingSpec' },
        change: makeChange(1),
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    const paused = makeRunDetails({
      run: makeRun({
        phase: { name: 'reviewingSpec' },
        change: makeChange(1),
      }),
      working: false,
    });
    getRunMock.mockResolvedValueOnce(working).mockResolvedValue(paused);
    runEventsMock
      .mockResolvedValueOnce({
        events: [{ at: 't1', kind: 'info', message: 'Primero' }],
        total: 1,
      })
      .mockResolvedValueOnce({
        events: [{ at: 't2', kind: 'info', message: 'Segundo' }],
        total: 2,
      });

    const view = renderRun();
    await flushMicrotasks();
    expect(await screen.findByText('Primero')).toBeInTheDocument();
    expect(screen.queryByText('Segundo')).not.toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(runEventsMock).toHaveBeenNthCalledWith(2, 'r1', 1);
    expect(screen.getByText('Primero')).toBeInTheDocument();
    expect(screen.getByText('Segundo')).toBeInTheDocument();
    expect(screen.getAllByText('Primero')).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(5000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    view.unmount();
  });

  it('un fallo de getRun se muestra y sigue consultando mientras trabajaba', async () => {
    vi.useFakeTimers();
    const working = makeRunDetails({
      run: makeRun({
        phase: { name: 'implementing', task: 0, attempt: 1 },
        change: makeChange(1),
      }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    getRunMock
      .mockResolvedValueOnce(working)
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se pudo consultar la ejecución.',
      })
      .mockResolvedValue(working);

    const view = renderRun();
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(await screen.findByText('No se pudo consultar la ejecución.')).toBeInTheDocument();
    expect(screen.getByText('Trabajando')).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(
      screen.queryByText('No se pudo consultar la ejecución.'),
    ).not.toBeInTheDocument();
    view.unmount();
  });

  it('un fallo de runEvents se muestra y sigue consultando mientras trabajaba', async () => {
    vi.useFakeTimers();
    const working = makeRunDetails({
      run: makeRun({ phase: { name: 'drafting' } }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    getRunMock.mockResolvedValue(working);
    runEventsMock
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se pudieron leer los sucesos.',
      })
      .mockResolvedValue({ events: [], total: 0 });

    const view = renderRun();
    await flushMicrotasks();
    expect(await screen.findByText('No se pudieron leer los sucesos.')).toBeInTheDocument();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(
      screen.queryByText('No se pudieron leer los sucesos.'),
    ).not.toBeInTheDocument();
    view.unmount();
  });

  it('descarta respuestas de otra ejecución al cambiar de runId', async () => {
    const oldPending = deferred<RunDetails>();
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') return oldPending.promise;
      return Promise.resolve(
        makeRunDetails({
          run: makeRun({
            id: 'r2',
            request: 'Ejecución dos',
            phase: { name: 'preparing' },
          }),
          working: false,
        }),
      );
    });
    const view = renderRun({ runId: 'r1' });
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledWith('r1');

    await view.rerender({ runId: 'r2' });
    expect(await screen.findByText('Ejecución dos')).toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledWith('r2');

    await act(async () => {
      oldPending.resolve(
        makeRunDetails({
          run: makeRun({
            id: 'r1',
            request: 'Ejecución uno tardía',
            phase: { name: 'preparing' },
          }),
          working: false,
        }),
      );
      await Promise.resolve();
    });
    expect(screen.queryByText('Ejecución uno tardía')).not.toBeInTheDocument();
    expect(screen.getByText('Ejecución dos')).toBeInTheDocument();
  });

  it('añade sucesos sin duplicados y solo hace scroll si el usuario ya estaba abajo', async () => {
    vi.useFakeTimers();
    const working = makeRunDetails({
      run: makeRun({ phase: { name: 'preparing' } }),
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
    });
    getRunMock.mockResolvedValue(working);
    runEventsMock
      .mockResolvedValueOnce({
        events: [{ at: '1', kind: 'info', message: 'Evento 1' }],
        total: 1,
      })
      .mockResolvedValueOnce({
        events: [{ at: '2', kind: 'warning', message: 'Evento 2' }],
        total: 2,
      })
      .mockResolvedValueOnce({
        events: [{ at: '3', kind: 'error', message: 'Evento 3' }],
        total: 3,
      });

    const view = renderRun();
    await flushMicrotasks();
    const region = screen.getByRole('region', { name: 'Sucesos' });
    Object.defineProperty(region, 'clientHeight', {
      configurable: true,
      value: 100,
    });
    Object.defineProperty(region, 'scrollHeight', {
      configurable: true,
      value: 500,
    });
    region.scrollTop = 0;

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(screen.getByText('Evento 2')).toBeInTheDocument();
    expect(region.scrollTop).toBe(0);

    region.scrollTop = 400;
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(screen.getByText('Evento 3')).toBeInTheDocument();
    expect(region.scrollTop).toBe(500);
    expect(screen.getAllByText('Evento 1')).toHaveLength(1);
    expect(screen.getAllByText('Evento 2')).toHaveLength(1);
    expect(screen.getAllByText('Evento 3')).toHaveLength(1);
    view.unmount();
  });

  it('pinta como texto el HTML de la petición y de los sucesos', async () => {
    const payload = '<img src=x onerror="window.__x=1">';
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          request: `Petición ${payload}`,
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    runEventsMock.mockResolvedValueOnce({
      events: [{ at: '1', kind: 'info', message: `Suceso ${payload}` }],
      total: 1,
    });

    renderRun();
    expect(await screen.findByText(`Suceso ${payload}`)).toBeInTheDocument();
    expect(screen.getByText(`Petición ${payload}`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });

  it('muestra el error inicial y permite reintentar', async () => {
    getRunMock
      .mockRejectedValueOnce({
        code: 'notFound',
        message: 'No se encontró la ejecución.',
      })
      .mockResolvedValueOnce(
        makeRunDetails({
          run: makeRun({ request: 'Recuperada' }),
          working: false,
        }),
      );
    renderRun();
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se encontró la ejecución.',
    );
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(await screen.findByText('Recuperada')).toBeInTheDocument();
  });
});
