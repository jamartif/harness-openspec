import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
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
  defaultModelLists,
  defaultModels,
} from '../test/fixtures';
import type {
  ApprovalView,
  Change,
  PullRequestInfo,
  ResultSummary,
  Review,
  Run,
  RunDetails,
  RunEvent,
} from './api';
import { getRunDraft } from './drafts';
import { resetModels } from './models.svelte';
import { correctionRequest } from './pullRequestComments';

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
  dismissFindingsMock,
  listModelsMock,
  pushTargetsMock,
  pushRunMock,
  createRepositoryMock,
  openPushedMock,
  pullRequestDraftMock,
  createPullRequestMock,
  refreshPullRequestMock,
  pullRequestCommentsMock,
  startCorrectionMock,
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
  dismissFindingsMock: vi.fn(),
  listModelsMock: vi.fn(),
  pushTargetsMock: vi.fn(),
  pushRunMock: vi.fn(),
  createRepositoryMock: vi.fn(),
  openPushedMock: vi.fn(),
  pullRequestDraftMock: vi.fn(),
  createPullRequestMock: vi.fn(),
  refreshPullRequestMock: vi.fn(),
  pullRequestCommentsMock: vi.fn(),
  startCorrectionMock: vi.fn(),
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
    dismissFindings: dismissFindingsMock,
    listModels: listModelsMock,
    pushTargets: pushTargetsMock,
    pushRun: pushRunMock,
    createRepository: createRepositoryMock,
    openPushed: openPushedMock,
    pullRequestDraft: pullRequestDraftMock,
    createPullRequest: createPullRequestMock,
    refreshPullRequest: refreshPullRequestMock,
    pullRequestComments: pullRequestCommentsMock,
    startCorrection: startCorrectionMock,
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

function makeChange(
  tasks = 3,
  overrides: Partial<Change> = {},
): Change {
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
    ...overrides,
  };
}

function makeSpecView(
  overrides: Omit<Partial<ApprovalView>, 'run'> & { run?: Partial<Run> } = {},
): ApprovalView {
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

function makeResultSummary(
  overrides: Partial<ResultSummary> = {},
): ResultSummary {
  return {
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
    ...overrides,
  };
}

function makeResultView(
  overrides: Omit<Partial<ApprovalView>, 'run'> & { run?: Partial<Run> } = {},
): ApprovalView {
  const run = makeRun({
    id: 'r1',
    phase: { name: 'awaitingResult' },
    change: makeChange(1),
    result: makeResultSummary(),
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
    projectName?: string;
    onRunChanged?: () => void;
    onOpenProjectSettings?: () => void;
  } = {},
) {
  return render(RunView, {
    runId: options.runId ?? 'r1',
    projectName: options.projectName,
    onRunChanged: options.onRunChanged,
    onOpenProjectSettings: options.onOpenProjectSettings,
  });
}

function notice(container: HTMLElement, key: string): HTMLElement {
  const element = container.querySelector<HTMLElement>(
    `[data-notice="${key}"]`,
  );
  expect(element, `notice ${key}`).not.toBeNull();
  return element!;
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
  dismissFindingsMock.mockReset();
  listModelsMock.mockReset();
  pushTargetsMock.mockReset();
  pushRunMock.mockReset();
  createRepositoryMock.mockReset();
  openPushedMock.mockReset();
  pullRequestDraftMock.mockReset();
  createPullRequestMock.mockReset();
  refreshPullRequestMock.mockReset();
  pullRequestCommentsMock.mockReset();
  startCorrectionMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(defaultModelLists());

  runEventsMock.mockResolvedValue({ events: [], total: 0 });
  resumeRunMock.mockResolvedValue(undefined);
  pauseRunMock.mockResolvedValue(undefined);
  decideRunMock.mockResolvedValue(undefined);
  retryRunMock.mockResolvedValue(undefined);
  reviseRunMock.mockResolvedValue(undefined);
  discardRunMock.mockResolvedValue(undefined);
  dismissFindingsMock.mockResolvedValue(undefined);
  pushTargetsMock.mockResolvedValue([]);
  pushRunMock.mockResolvedValue(undefined);
  createRepositoryMock.mockResolvedValue(undefined);
  openPushedMock.mockResolvedValue(undefined);
  pullRequestDraftMock.mockResolvedValue({
    title: 'Añadir envío gratis',
    body: '## Por qué\n\nTexto propuesto.',
    repo: 'equipo/proyecto',
    base: 'main',
    head: 'harness/r1',
    problem: null,
  });
  createPullRequestMock.mockResolvedValue(undefined);
  refreshPullRequestMock.mockResolvedValue(undefined);
  pullRequestCommentsMock.mockResolvedValue({
    number: 7,
    repo: 'equipo/proyecto',
    upToDate: true,
    truncated: false,
    open: true,
    comments: [],
  });
  startCorrectionMock.mockResolvedValue('r9');
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('RunView: situaciones de la ejecución', () => {
  it('trabajando: cabecera, vía, tareas, modelo, tiempo y descripción de Pausar', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    const change = makeChange(3);
    change.tasks[0].commit = 'abc';
    const run = makeRun({
      id: 'r1',
      createdAt: '2026-12-24T10:00:00Z',
      phase: { name: 'implementing', task: 1, attempt: 2 },
      change,
    });
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run,
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );

    const view = renderRun({ projectName: 'Ariadna' });
    await flushMicrotasks();

    expect(
      screen.getByRole('heading', { level: 1, name: 'Añadir envío gratis' }),
    ).toBeInTheDocument();
    expect(view.container.querySelector('.run-meta')?.textContent).toBe(
      'Cambio en Ariadna desde main, pedido hace un momento',
    );

    const steps = screen
      .getAllByRole('listitem')
      .filter((item) => item.getAttribute('aria-current') === 'step');
    expect(steps).toHaveLength(1);
    expect(steps[0]).toHaveTextContent('Implementar');
    expect(steps[0]).toHaveAttribute('aria-current', 'step');

    const taskItems = [...document.querySelectorAll('li.task')];
    expect(taskItems[0]).toHaveTextContent('Hecha');
    expect(taskItems[1]).toHaveTextContent('En curso');
    expect(taskItems[2]).toHaveTextContent('Pendiente');

    const title = screen.getByText('Implementa la tarea 2 de 3. Segundo intento');
    expect(title).toHaveAttribute('role', 'status');
    expect(title).not.toHaveTextContent('5 s');
    const note = screen.getByText(
      'deepseek-v4.1-flash con OpenCode, 5 s',
    );
    expect(note).not.toHaveAttribute('aria-live');
    expect(note.closest('[role="status"]')).toBeNull();
    expect(title.textContent).not.toContain('deepseek-v4.1-flash');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(
      screen.getByText('deepseek-v4.1-flash con OpenCode, 6 s'),
    ).toBeInTheDocument();

    const pause = screen.getByRole('button', { name: 'Pausar' });
    const pauseNote = screen.getByText(
      'Al continuar se repite el paso actual.',
    );
    expect(pause).toHaveAttribute('aria-describedby', pauseNote.id);
    expect(pauseNote).toBeVisible();
    expect(
      screen.queryByRole('button', { name: 'Descartar' }),
    ).not.toBeInTheDocument();
    view.unmount();
  });

  it('en drafting no muestra tareas ni segundo intento y sí el modelo', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' } }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    await flushMicrotasks();
    expect(
      screen.getByText('Redacta la propuesta. Después podrás leer la propuesta y decidir.'),
    ).toBeInTheDocument();
    expect(screen.getByText('Redacta la propuesta')).toBeInTheDocument();
    expect(
      screen.getByText('claude-opus-5-6 con Claude, 5 s'),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Tarea /)).not.toBeInTheDocument();
    expect(screen.queryByText(/Segundo intento/)).not.toBeInTheDocument();
  });

  it.each([
    ['codex' as const, 'gpt-5.2-codex', 'gpt-5.2-codex con Codex, 5 s'],
    ['copilot' as const, 'auto', 'auto con GitHub Copilot, 5 s'],
  ])('muestra el nombre de %s en la nota del modelo', async (cli, model, expected) => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:05Z'));
    const models = defaultModels();
    models.drafter = { cli, model };
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' }, models }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    await flushMicrotasks();
    expect(screen.getByText(expected)).toBeInTheDocument();
  });

  it('en la tarea de reproducción muestra su título y el segundo intento', async () => {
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
    expect(await screen.findByText('Reproducir el bug')).toBeInTheDocument();
    expect(
      screen.getByText('Implementa la tarea 1 de 3. Segundo intento'),
    ).toBeInTheDocument();
  });

  it('Pausar pasa a Pausando… y luego refresca a En pausa', async () => {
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
    expect(
      screen.getByRole('button', { name: 'Pausando…' }),
    ).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(await screen.findByText('En pausa')).toBeInTheDocument();
    expect(
      screen.getByText('Se conserva el trabajo terminado.'),
    ).toBeInTheDocument();
    const resume = screen.getByRole('button', { name: 'Continuar' });
    expect(resume).toHaveClass('primary');
    expect(screen.getByRole('button', { name: 'Descartar' })).toBeInTheDocument();
    expect(getRunMock.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it('en pausa con error la barra avisa y Continuar reintenta aunque la primera respuesta diga working false', async () => {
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
    expect(screen.getByText('Se detuvo por un error')).toBeInTheDocument();
    expect(screen.getByText('La comprobación falló.')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('La comprobación falló.');
    const resume = screen.getByRole('button', { name: 'Continuar' });
    expect(resume).toHaveClass('turn');

    fireEvent.click(resume);
    await flushMicrotasks();
    expect(resumeRunMock).toHaveBeenCalledWith('r1');
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.getByText('En pausa')).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Revisa el código con otro agente')).toBeInTheDocument();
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
    expect(screen.getByText('En pausa')).toBeInTheDocument();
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
      await screen.findByRole('heading', { name: 'Descartada' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/El trabajo no entregado se ha borrado/),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Descartar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Copiar' })).not.toBeInTheDocument();
  });

  it('muestra en discarded la petición, que se borró el trabajo y ninguna acción', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Petición descartada',
          phase: { name: 'discarded' },
        }),
        working: false,
      }),
    );
    renderRun();
    expect(
      await screen.findByRole('heading', { name: 'Descartada' }),
    ).toBeInTheDocument();
    expect(screen.getAllByText('Petición descartada').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/El trabajo no entregado se ha borrado/)).toBeInTheDocument();
    expect(screen.queryByRole('list', { name: 'Progreso' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Descartar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Pausar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Continuar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Copiar órdenes' })).not.toBeInTheDocument();
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent)).toEqual([
      'Resumen',
      'Registro',
    ]);
  });
});

describe('RunView: aprobaciones', () => {
  it('awaitingSpec pinta con la ApprovalView (su run y su tree) y desactiva botones mientras envía', async () => {
    const getRunRun = makeRun({
      id: 'r1',
      request: 'Petición desde getRun',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1, { title: 'Propuesta getRun' }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: getRunRun, working: false }),
    );
    const view = makeSpecView({
      run: {
        request: 'Petición desde la vista',
        change: makeChange(1, { title: 'Propuesta vista' }),
        id: 'r1',
      },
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
      await screen.findByRole('heading', { level: 1, name: 'Propuesta vista' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Propuesta getRun' }),
    ).not.toBeInTheDocument();
    expect(await screen.findByText('Documento de la propuesta.')).toBeInTheDocument();
    expect(approvalViewMock).toHaveBeenCalledWith('r1');

    const approve = screen.getByRole('button', { name: 'Aprobar propuesta' });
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
    expect(await screen.findByText('Redacta la propuesta')).toBeInTheDocument();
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

    const view = renderRun();
    expect(
      await screen.findByRole('heading', { name: 'Propuesta vieja' }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar propuesta' }));
    await flushMicrotasks();
    await waitFor(() => expect(approvalViewMock).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByRole('heading', { name: 'Propuesta nueva' }),
    ).toBeInTheDocument();
    const stale = notice(view.container, 'stale');
    expect(stale).toHaveTextContent(
      'El contenido ha cambiado desde que se mostró. Se ha cargado la versión actual; revísala y vuelve a decidir.',
    );
    expect(decideRunMock).toHaveBeenCalledTimes(1);
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'approve',
      tree: 'arbol-viejo',
    });

    const newApprove = await screen.findByRole('button', {
      name: 'Aprobar propuesta',
    });
    expect(newApprove).not.toBeDisabled();
    fireEvent.click(newApprove);
    await flushMicrotasks();
    expect(decideRunMock).toHaveBeenCalledTimes(2);
    expect(decideRunMock).toHaveBeenLastCalledWith('r1', {
      kind: 'approve',
      tree: 'arbol-nuevo',
    });
  });

  it('stale que no se puede recargar deja el error con Reintentar y sin aprobar', async () => {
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
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar propuesta' }));
    expect(
      await screen.findByText('No se pudo recargar la propuesta.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeInTheDocument();
  });

  it('mientras carga la propuesta la barra lo dice, el resumen queda vacío y no ofrece aprobar', async () => {
    const pending = deferred<ApprovalView>();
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
    approvalViewMock.mockReturnValueOnce(pending.promise);

    renderRun();
    expect(
      await screen.findByText('Cargando propuesta…'),
    ).toBeInTheDocument();
    expect(screen.getByRole('tabpanel').textContent?.trim()).toBe('');
    expect(
      screen.queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Pedir cambios' }),
    ).not.toBeInTheDocument();

    pending.resolve(makeSpecView());
    await flushMicrotasks();
    expect(
      await screen.findByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Documento de la propuesta.')).toBeInTheDocument();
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
    expect(
      screen.queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(
      await screen.findByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    expect(approvalViewMock).toHaveBeenCalledTimes(2);
  });

  it('un error al aprobar se muestra en la barra y conserva la vista', async () => {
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
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar propuesta' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Otra acción está en marcha.',
    );
    expect(screen.getByText('Documento de la propuesta.')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeDisabled();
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
    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(
      screen.getByText(
        'Se crea la rama harness/r1 en tu repositorio. Sin push ni merge.',
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Crear la rama' }));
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
    await screen.findByRole('button', { name: 'Pedir cambios' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Renombra la variable',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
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
    await screen.findByRole('button', { name: 'Pedir cambios' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.click(
      screen.getByRole('radio', { name: /Cambiar lo especificado/ }),
    );
    await user.type(
      screen.getByLabelText('Comentario para cambiar lo especificado'),
      'Cambia el alcance',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenCalledWith('r1', {
        kind: 'requestChanges',
        tree: 'arbol-result',
        comment: 'Cambia el alcance',
        scope: 'spec',
      }),
    );
  });

  it('awaitingResult actualiza con el run de la ApprovalView y el diff está en Cambios', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Petición getRun',
          phase: { name: 'awaitingResult' },
          change: makeChange(1, { title: 'Título getRun' }),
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
          change: makeChange(1, { title: 'Título vista resultado' }),
        },
      }),
    );

    renderRun();
    expect(
      await screen.findByRole('heading', { name: 'Título vista resultado' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Título getRun' }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText('-viejo')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Cambios (1)' }));
    expect(screen.getByText('-viejo')).toBeInTheDocument();
    expect(screen.getByText('+nuevo')).toBeInTheDocument();
  });

  it('awaitingSpec muestra los cambios de especificaciones que vienen en la ApprovalView', async () => {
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
    approvalViewMock.mockResolvedValueOnce(
      makeSpecView({
        run: { id: 'r1', phase: { name: 'awaitingSpec' } },
        specChanges: [
          {
            capability: 'cesta',
            requirement: 'Envío gratis',
            kind: 'modified',
            before: 'El envío es gratis desde 50 €.',
            after: 'El envío es gratis desde 40 €.',
          },
        ],
      }),
    );

    renderRun();
    expect(
      await screen.findByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).toBeInTheDocument();
    expect(screen.getByText('Envío gratis')).toBeInTheDocument();
  });

  it('awaitingResult muestra los cambios de especificaciones que vienen en la ApprovalView', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'awaitingResult' },
          change: makeChange(1),
        }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(
      makeResultView({
        run: { id: 'r1', phase: { name: 'awaitingResult' } },
        specChanges: [
          {
            capability: 'cesta',
            requirement: 'Envío gratis',
            kind: 'removed',
            before: 'El envío es gratis.',
            after: '',
          },
        ],
      }),
    );

    renderRun();
    expect(
      await screen.findByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).toBeInTheDocument();
    expect(screen.getByText('se quita entero')).toBeInTheDocument();
  });

  it('tras una decisión vuelve a consultar aunque la primera respuesta diga working false', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:00Z'));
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
    expect(
      await screen.findByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar propuesta' }));
    await flushMicrotasks();
    expect(decideRunMock).toHaveBeenCalledTimes(1);
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.getByText('En pausa')).toBeInTheDocument();
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Redacta la propuesta')).toBeInTheDocument();
    view.unmount();
  });

  it('el aviso de comprobaciones que ya fallaban lleva a Comprobaciones y abre la configuración', async () => {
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
    const view = renderRun({ onOpenProjectSettings });

    const baselineNotice = await waitFor(() =>
      notice(view.container, 'baseline'),
    );
    expect(baselineNotice).toHaveTextContent(
      /La comprobación «lint» ya fallaba antes de empezar: no detectará errores nuevos/,
    );
    expect(
      screen.queryByText(/avisos antes de decidir/),
    ).not.toBeInTheDocument();

    await user.click(within(baselineNotice).getByRole('button', { name: 'Ver' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute(
      'id',
      'panel-comprobaciones',
    );
    expect(screen.getByRole('heading', { name: 'Al empezar' })).toBeInTheDocument();
    expect(screen.getByText('lint')).toBeInTheDocument();
    expect(screen.getByRole('tabpanel')).toHaveTextContent(
      /Si su comando está mal, corrígelo en la configuración/,
    );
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
      screen.queryByRole('heading', { name: 'Qué ocurre' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'La prueba de que está arreglado' }),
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
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, 'Cambia la pregunta');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo enviar el comentario.',
    );
    expect(textarea).toHaveValue('Cambia la pregunta');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('Cambia la pregunta');
    expect(screen.getByText('Documento de la propuesta.')).toBeInTheDocument();
  });
});

describe('RunView: pestañas', () => {
  it('muestra solo las pestañas con contenido en orden, con panel ARIA y sin montar las inactivas', async () => {
    const view = makeSpecView({
      run: {
        id: 'r1',
        phase: { name: 'awaitingSpec' },
        change: makeChange(2, {
          openQuestions: [],
          tasks: [
            {
              title: 'Tarea uno',
              instructions: 'Haz **esto**',
              files: ['src/a.ts'],
              commit: null,
              lastFailure: null,
            },
            {
              title: 'Tarea dos',
              instructions: 'Y esto',
              files: ['src/b.ts'],
              commit: null,
              lastFailure: null,
            },
          ],
        }),
        baseline: [
          {
            name: 'tests',
            passed: true,
            failedBefore: false,
            outputTail: '',
            durationMs: 1,
          },
          {
            name: 'lint',
            passed: false,
            failedBefore: false,
            outputTail: 'error',
            durationMs: 1,
          },
        ],
        specReviews: [
          {
            kind: 'comprehension',
            round: 1,
            summary: 'Resumen',
            findings: [
              {
                blocking: true,
                quote: 'cita',
                problem: 'problema',
                suggestion: '',
              },
              {
                blocking: false,
                quote: 'cita 2',
                problem: 'problema 2',
                suggestion: '',
              },
            ],
          },
        ],
      },
      documents: [
        { path: 'proposal.md', content: 'Primero' },
        { path: 'design.md', content: 'Segundo' },
      ],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: view.run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(view);

    renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });

    const tabLabels = screen.getAllByRole('tab').map((tab) => tab.textContent);
    expect(tabLabels).toEqual([
      'Resumen',
      'Tareas (2)',
      'Comprobaciones (2)',
      'Documentos',
      'Revisión (2)',
      'Registro',
    ]);
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-resumen');
    expect(screen.getByRole('tabpanel')).toHaveAttribute(
      'aria-labelledby',
      'tab-resumen',
    );

    fireEvent.click(screen.getByRole('tab', { name: 'Tareas (2)' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-tareas');
    expect(screen.getByText('Tarea uno')).toBeInTheDocument();
    expect(screen.getByText('esto').tagName).toBe('STRONG');
    expect(screen.queryByText('Primero')).not.toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Sucesos' })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Documentos' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-documentos');
    const docs = [...document.querySelectorAll('details.document-item')];
    expect(docs).toHaveLength(2);
    expect(docs[0]).toHaveAttribute('open');
    expect(docs[1]).not.toHaveAttribute('open');
    expect(screen.queryByText('Tarea uno')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-registro');
    expect(screen.getByText('Petición')).toBeInTheDocument();
    expect(screen.getByText('Sin sucesos.')).toBeInTheDocument();
  });

  it('sin tareas, documentos, comprobaciones ni revisiones solo quedan Resumen y Registro', async () => {
    const view = makeSpecView({
      run: {
        id: 'r1',
        phase: { name: 'awaitingSpec' },
        change: makeChange(0, { openQuestions: [], tasks: [] }),
        baseline: [],
        specReviews: [],
      },
      documents: [],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: view.run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(view);
    renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent)).toEqual([
      'Resumen',
      'Registro',
    ]);
  });

  it('run.result no se borra al volver a la propuesta: Comprobaciones y Revisión eligen por fase', async () => {
    const baseline = [
      {
        name: 'base',
        passed: false,
        failedBefore: false,
        outputTail: 'fallo de base',
        durationMs: 1,
      },
    ];
    const result = makeResultSummary({
      checks: [
        {
          name: 'con-el-cambio',
          passed: true,
          failedBefore: false,
          outputTail: '',
          durationMs: 2,
        },
      ],
    });
    const specReviews = [
      {
        kind: 'comprehension' as const,
        round: 1,
        summary: 'Resumen de la propuesta',
        findings: [
          {
            blocking: false,
            quote: 'cita',
            problem: 'problema propuesta',
            suggestion: '',
          },
        ],
      },
    ];
    const diffReviews = [
      {
        kind: 'diff' as const,
        round: 1,
        summary: 'Revisión del código',
        findings: [
          {
            blocking: true,
            quote: 'cita',
            problem: 'problema código',
            suggestion: '',
          },
          {
            blocking: false,
            quote: 'cita',
            problem: 'problema código dos',
            suggestion: '',
          },
        ],
      },
    ];
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      baseline,
      result,
      specReviews,
      diffReviews,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));

    renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(
      screen.getByRole('tab', { name: 'Comprobaciones (1)' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: 'Revisión (1)' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Comprobaciones (1)' }));
    expect(screen.getByRole('heading', { name: 'Al empezar' })).toBeInTheDocument();
    expect(screen.getByText('base')).toBeInTheDocument();
    expect(screen.queryByText('con-el-cambio')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(screen.getByText('Resumen de la propuesta')).toBeInTheDocument();
    expect(screen.queryByText('Revisión del código')).not.toBeInTheDocument();
  });

  it('al cambiar de fase vuelve a Resumen salvo entre dos fases de trabajo seguidas', async () => {
    vi.useFakeTimers();
    const working = (phase: Run['phase']) =>
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase,
          change: makeChange(2),
        }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      });
    const resultRun = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(2),
      result: makeResultSummary(),
    });
    getRunMock
      .mockResolvedValueOnce(working({ name: 'implementing', task: 0, attempt: 1 }))
      .mockResolvedValueOnce(working({ name: 'reviewingDiff' }))
      .mockResolvedValueOnce(
        makeRunDetails({ run: resultRun, working: false }),
      );
    approvalViewMock.mockResolvedValue(makeResultView({ run: resultRun }));

    const view = renderRun();
    await flushMicrotasks();
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(
      screen.getByRole('tab', { name: 'Registro' }),
    ).toHaveAttribute('aria-selected', 'true');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(
      screen.getByRole('tab', { name: 'Registro' }),
    ).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-registro');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    await waitFor(() =>
      expect(
        screen.getByRole('tab', { name: 'Resumen' }),
      ).toHaveAttribute('aria-selected', 'true'),
    );
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-resumen');
    view.unmount();
  });

  it('al cambiar de ejecución vuelve a Resumen', async () => {
    const r1 = makeRun({
      id: 'r1',
      phase: { name: 'implementing', task: 0, attempt: 1 },
      change: makeChange(2),
    });
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') {
        return Promise.resolve(
          makeRunDetails({ run: r1, working: false }),
        );
      }
      return Promise.resolve(
        makeRunDetails({
          run: makeRun({
            id: 'r2',
            phase: { name: 'implementing', task: 0, attempt: 1 },
            change: makeChange(2),
          }),
          working: false,
        }),
      );
    });
    const view = renderRun({ runId: 'r1' });
    await screen.findByText('En pausa');
    fireEvent.click(screen.getByRole('tab', { name: 'Tareas (2)' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-tareas');

    await view.rerender({ runId: 'r2' });
    await waitFor(() =>
      expect(
        screen.getByRole('tab', { name: 'Resumen' }),
      ).toHaveAttribute('aria-selected', 'true'),
    );
  });

  it('con baselinePending muestra Comprobaciones aunque no haya resultados', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      baseline: [],
      baselinePending: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run,
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    renderRun();
    await flushMicrotasks();

    const tab = screen.getByRole('tab', { name: 'Comprobaciones' });
    fireEvent.click(tab);
    expect(screen.getByRole('heading', { name: 'Al empezar' })).toBeInTheDocument();
    expect(
      screen.getByText('Se están comprobando mientras se prepara la propuesta.'),
    ).toBeInTheDocument();
    expect(screen.queryByText('Sin comprobaciones.')).not.toBeInTheDocument();
  });

  it('con baselinePending en pausa dice que se comprobarán al continuar', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      baseline: [],
      baselinePending: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    renderRun();
    await flushMicrotasks();

    fireEvent.click(screen.getByRole('tab', { name: 'Comprobaciones' }));
    expect(screen.getByText('Se comprobarán al continuar.')).toBeInTheDocument();
    expect(
      screen.queryByText('Se están comprobando mientras se prepara la propuesta.'),
    ).not.toBeInTheDocument();
  });

  it('con baselinePending y ayuda dice que se comprobarán al continuar', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'needsHelp' },
      baseline: [],
      baselinePending: true,
      help: {
        reason: 'No se pudieron ejecutar las comprobaciones',
        detail: 'Detalle de la ayuda.',
        resumePhase: { name: 'drafting' },
      },
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    renderRun();
    await flushMicrotasks();

    fireEvent.click(screen.getByRole('tab', { name: 'Comprobaciones' }));
    expect(screen.getByText('Se comprobarán al continuar.')).toBeInTheDocument();
    expect(
      screen.queryByText('Se están comprobando mientras se prepara la propuesta.'),
    ).not.toBeInTheDocument();
  });

  it('con resultado y sin baselinePending muestra la lista de siempre', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      baseline: [
        {
          name: 'tests',
          passed: true,
          failedBefore: false,
          outputTail: '',
          durationMs: 10,
        },
      ],
      baselinePending: false,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    renderRun();
    await flushMicrotasks();

    expect(
      screen.getByRole('tab', { name: 'Comprobaciones (1)' }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Comprobaciones (1)' }));
    expect(screen.getByText('tests')).toBeInTheDocument();
    expect(screen.queryByText('Se están comprobando mientras se prepara la propuesta.')).not.toBeInTheDocument();
    expect(screen.queryByText('Se comprobarán al continuar.')).not.toBeInTheDocument();
  });

  it('sin el campo mantiene el contador de la pestaña y no la muestra vacía', async () => {
    const withChecks = makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      baseline: [
        {
          name: 'tests',
          passed: true,
          failedBefore: false,
          outputTail: '',
          durationMs: 10,
        },
      ],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: withChecks, working: false }),
    );
    const first = renderRun();
    await flushMicrotasks();
    expect(
      screen.getByRole('tab', { name: 'Comprobaciones (1)' }),
    ).toBeInTheDocument();
    first.unmount();

    const empty = makeRun({
      id: 'r1',
      phase: { name: 'drafting' },
      baseline: [],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: empty, working: false }),
    );
    renderRun();
    await flushMicrotasks();
    expect(screen.getAllByRole('tab').map((tab) => tab.textContent)).toEqual([
      'Resumen',
      'Registro',
    ]);
  });
});

describe('RunView: avisos junto a la decisión', () => {
  it('muestra los bloqueantes con el problema de cada uno y Ver abre Revisión', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specReviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Resumen de revisión',
          findings: [
            {
              blocking: true,
              quote: 'cita',
              problem: 'problema grave',
              suggestion: '',
            },
            {
              blocking: true,
              quote: 'cita 2',
              problem: 'otro grave',
              suggestion: '',
            },
            {
              blocking: false,
              quote: 'cita 3',
              problem: 'menor',
              suggestion: '',
            },
          ],
        },
      ],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });

    const blocking = notice(view.container, 'blocking');
    expect(blocking).toHaveTextContent(
      'Hay 2 hallazgos bloqueantes sin resolver en la última revisión.',
    );
    expect(within(blocking).getByText('problema grave')).toBeInTheDocument();
    expect(within(blocking).getByText('otro grave')).toBeInTheDocument();
    expect(within(blocking).queryByText('menor')).not.toBeInTheDocument();

    await user.click(within(blocking).getByRole('button', { name: 'Ver' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-revision');
    expect(screen.getByText('Resumen de revisión')).toBeInTheDocument();
    expect(screen.getAllByText('problema grave').length).toBeGreaterThanOrEqual(2);
  });

  it('avisa de que no hay test que demuestre el arreglo al aprobar la propuesta', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      kind: 'bug',
      change: makeChange(1, {
        noReproductionReason: 'Es un defecto visual sin comprobación automática.',
        openQuestions: [],
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    const noRepro = notice(view.container, 'no-reproduction');
    expect(noRepro).toHaveTextContent(
      'No hay un test que demuestre el arreglo: Es un defecto visual sin comprobación automática.',
    );
    expect(within(noRepro).queryByRole('button', { name: 'Ver' })).not.toBeInTheDocument();
  });

  it('avisa de que no hay test que demuestre el arreglo al aprobar el resultado', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      kind: 'bug',
      change: makeChange(1, {
        noReproductionReason: 'No se puede automatizar.',
        openQuestions: [],
      }),
      result: makeResultSummary(),
      reproduction: null,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(notice(view.container, 'no-reproduction')).toHaveTextContent(
      'No hay un test que demuestre el arreglo: No se puede automatizar.',
    );
  });

  it('avisa cuando el test de la reproducción cambió después', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      kind: 'bug',
      change: makeChange(1, { openQuestions: [] }),
      result: makeResultSummary({ reproductionChanged: true }),
      reproduction: {
        checks: [
          {
            name: 'tests',
            passed: false,
            failedBefore: false,
            outputTail: 'fallo',
            durationMs: 1,
          },
        ],
        commit: 'abc',
        testFiles: ['tests/a.test.ts'],
        files: [],
      },
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(notice(view.container, 'reproduction-changed')).toHaveTextContent(
      'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
    );
    expect(
      screen.getAllByText(
        'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
      ).length,
    ).toBeGreaterThanOrEqual(2);
  });

  it('avisa de tests existentes modificados y Ver abre Cambios', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary({
        modifiedTests: ['tests/envio.test.ts'],
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    const modified = notice(view.container, 'modified-tests');
    expect(modified).toHaveTextContent(
      'Tests existentes modificados: revísalos antes de aprobar.',
    );
    expect(within(modified).getByText('tests/envio.test.ts')).toBeInTheDocument();
    await user.click(within(modified).getByRole('button', { name: 'Ver' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-cambios');
  });

  it('avisa de archivos binarios y Ver abre Cambios', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary({
        files: [
          {
            path: 'logo.png',
            status: 'added',
            oldPath: null,
            onlyAdditions: false,
            binary: true,
          },
        ],
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    const binary = notice(view.container, 'binary');
    expect(binary).toHaveTextContent(
      'Hay 1 archivo binario: su contenido no se puede mostrar.',
    );
    expect(within(binary).getByText('logo.png')).toBeInTheDocument();
    await user.click(within(binary).getByRole('button', { name: 'Ver' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-cambios');
  });

  it('avisa de que el resultado no se ha verificado', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary({ checks: [] }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    const unverified = notice(view.container, 'unverified');
    expect(unverified).toHaveTextContent('Este resultado no se ha verificado');
    expect(
      within(unverified).queryByRole('button', { name: 'Ver' }),
    ).not.toBeInTheDocument();
  });

  it('muestra todos los avisos en orden y con su recuento', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'awaitingSpec' },
          change: makeChange(1),
          baseline: [
            {
              name: 'lint',
              passed: false,
              failedBefore: false,
              outputTail: 'no existe',
              durationMs: 1,
            },
          ],
        }),
        working: false,
      }),
    );
    const first = makeSpecView();
    const second = makeSpecView({
      run: {
        id: 'r1',
        phase: { name: 'awaitingSpec' },
        change: makeChange(1, {
          noReproductionReason: 'Es visual.',
          openQuestions: [],
        }),
        baseline: [
          {
            name: 'lint',
            passed: false,
            failedBefore: false,
            outputTail: 'no existe',
            durationMs: 1,
          },
        ],
        specReviews: [
          {
            kind: 'design',
            round: 1,
            summary: 'Resumen',
            findings: [
              {
                blocking: true,
                quote: 'cita',
                problem: 'problema grave',
                suggestion: '',
              },
            ],
          },
        ],
      },
    });
    approvalViewMock
      .mockResolvedValueOnce(first)
      .mockResolvedValueOnce(second);
    decideRunMock.mockRejectedValueOnce({ code: 'stale', message: 'Cambió.' });

    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    fireEvent.click(screen.getByRole('button', { name: 'Aprobar propuesta' }));
    await waitFor(() => notice(view.container, 'stale'));
    const keys = [
      ...view.container.querySelectorAll<HTMLElement>('[data-notice]'),
    ].map((element) => element.dataset.notice);
    expect(keys).toEqual([
      'stale',
      'blocking',
      'baseline',
      'no-reproduction',
    ]);
    expect(screen.getByText('4 avisos antes de decidir')).toBeInTheDocument();
  });

  it('actionError es el primero entre todos los avisos del resultado', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary({
        checks: [],
        modifiedTests: ['tests/a.test.ts'],
        files: [
          {
            path: 'logo.png',
            status: 'added',
            oldPath: null,
            onlyAdditions: false,
            binary: true,
          },
        ],
      }),
      diffReviews: [
        {
          kind: 'diff',
          round: 1,
          summary: 'Revisión',
          findings: [
            {
              blocking: true,
              quote: 'cita',
              problem: 'problema grave',
              suggestion: '',
            },
          ],
        },
      ],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    decideRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Otra acción está en marcha.',
    });

    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    await user.click(screen.getByRole('button', { name: 'Crear la rama' }));
    await screen.findByText('Otra acción está en marcha.');
    const keys = [
      ...view.container.querySelectorAll<HTMLElement>('[data-notice]'),
    ].map((element) => element.dataset.notice);
    expect(keys).toEqual([
      'action-error',
      'blocking',
      'modified-tests',
      'binary',
      'unverified',
    ]);
    expect(screen.getByText('5 avisos antes de decidir')).toBeInTheDocument();
  });

  it('avisa de los datos sin comprobar de la propuesta con el aviso y Ver abre Resumen', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1, {
        unverified: ['El modelo gpt-5.2-codex existe en la CLI'],
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });

    const unverified = notice(view.container, 'unverified');
    expect(unverified).toHaveTextContent(
      'La propuesta da por bueno 1 dato sin comprobar.',
    );
    expect(
      within(unverified).getByText('El modelo gpt-5.2-codex existe en la CLI'),
    ).toBeInTheDocument();
    expect(
      within(unverified).queryByRole('button', { name: 'Ver' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: '1 dato sin comprobar' }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute(
      'id',
      'panel-registro',
    );
    await user.click(within(unverified).getByRole('button', { name: 'Ver' }));
    expect(screen.getByRole('tabpanel')).toHaveAttribute(
      'id',
      'panel-resumen',
    );
  });

  it('en plural cuenta solo los datos no vacíos sin comprobar', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1, {
        unverified: ['Primer dato', '   ', 'Segundo dato', ''],
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });

    const unverified = notice(view.container, 'unverified');
    expect(unverified).toHaveTextContent(
      'La propuesta da por buenos 2 datos sin comprobar.',
    );
    expect(
      unverified.querySelectorAll('.notice-items li'),
    ).toHaveLength(2);
    expect(within(unverified).getByText('Primer dato')).toBeInTheDocument();
    expect(within(unverified).getByText('Segundo dato')).toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: '2 datos sin comprobar' }),
    ).toBeInTheDocument();
  });

  it('una ejecución antigua sin unverified o con valores vacíos no muestra el aviso', async () => {
    const blankRun = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1, { unverified: ['', '   '] }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: blankRun, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: blankRun }));
    const first = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(
      first.container.querySelector('[data-notice="unverified"]'),
    ).toBeNull();
    expect(
      screen.queryByRole('region', { name: 'Sin comprobar' }),
    ).not.toBeInTheDocument();
    first.unmount();

    const oldRun = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: oldRun, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: oldRun }));
    const second = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(
      second.container.querySelector('[data-notice="unverified"]'),
    ).toBeNull();
    expect(
      screen.queryByRole('region', { name: 'Sin comprobar' }),
    ).not.toBeInTheDocument();
  });
});

describe('RunView: ayuda', () => {
  function helpDetails(options: {
    id?: string;
    resumePhase?: Run['help'] extends infer H
      ? H extends { resumePhase: infer P }
        ? P
        : never
      : never;
    models?: Run['models'];
    reason?: string;
    detail?: string;
  } = {}): RunDetails {
    return makeRunDetails({
      run: makeRun({
        id: options.id ?? 'r1',
        phase: { name: 'needsHelp' },
        models: options.models ?? defaultModels(),
        help: {
          reason: options.reason ?? 'El modelo no está disponible.',
          detail: options.detail ?? 'Detalle completo\nde la ayuda.',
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

  it('el resumen va antes que los sucesos, que están en Registro, y la barra al final', async () => {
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
      screen.getByRole('heading', { name: 'El modelo no está disponible.' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('region', { name: 'Sucesos' }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    const eventsRegion = screen.getByRole('region', { name: 'Sucesos' });
    expect(within(eventsRegion).getByText('Evento 1')).toBeInTheDocument();
    const bar = document.querySelector('footer.decision-bar') as HTMLElement;
    expect(isBefore(eventsRegion, bar)).toBe(true);
    help.unmount();

    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({ phase: { name: 'drafting' } }),
        working: true,
        workingSince: '2026-12-24T10:00:00Z',
      }),
    );
    const workingView = renderRun();
    await flushMicrotasks();
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    const workingEvents = screen.getByRole('region', { name: 'Sucesos' });
    const workingBar = document.querySelector('footer.decision-bar') as HTMLElement;
    expect(isBefore(workingEvents, workingBar)).toBe(true);
    workingView.unmount();
  });

  it('muestra motivo y detalle en Resumen, y reintenta con null si no cambian los modelos', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:00:00Z'));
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
    expect(
      screen.getByRole('heading', { name: 'El modelo no está disponible.' }),
    ).toBeInTheDocument();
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
    expect(retryRunMock).toHaveBeenCalledWith('r1', null, null);
    expect(getRunMock).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(3);
    expect(screen.getByText('Redacta la propuesta')).toBeInTheDocument();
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
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const model = screen.getByLabelText('Modelo para implementar');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'glm-5' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'opencode-go/glm-5');
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    await waitFor(() =>
      expect(retryRunMock).toHaveBeenCalledWith(
        'r1',
        {
          drafter: { cli: 'claude', model: 'claude-opus-5-6' },
          reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
          implementer: { cli: 'opencode', model: 'opencode-go/glm-5' },
          escalation: null,
        },
        null,
      ),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los modelos.',
    );
    const error = screen.getByText('Escribe un modelo válido.');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', error.id);
    expect(model).toHaveValue('opencode-go/glm-5');
  });

  it('Corregir la propuesta envía el comentario, desactiva y vuelve a consultar', async () => {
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
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Revisa el diagnóstico');
    const send = screen.getByRole('button', { name: 'Enviar' });
    const cancel = screen.getByRole('button', { name: 'Cancelar' });
    await user.click(send);
    await flushMicrotasks();

    expect(reviseRunMock).toHaveBeenCalledWith('r1', 'Revisa el diagnóstico');
    expect(send).toBeDisabled();
    expect(cancel).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(await screen.findByText('Redacta la propuesta')).toBeInTheDocument();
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
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Cambia el test');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo corregir la propuesta.',
    );
    expect(textarea).toHaveValue('Cambia el test');
    expect(screen.getByRole('button', { name: 'Enviar' })).not.toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).not.toBeDisabled();
  });

  it('no ofrece Corregir la propuesta si la ayuda no viene de implementar', async () => {
    getRunMock.mockResolvedValueOnce(
      helpDetails({ resumePhase: { name: 'preparing' } }),
    );
    renderRun();
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });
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
        helpDetails({
          id: 'r2',
          reason: 'Otra ayuda.',
          detail: 'Detalle de r2',
        }),
      );
    });
    const view = renderRun({ runId: 'r1' });
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Comentario de r1');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await view.rerender({ runId: 'r2' });
    expect(
      await screen.findByRole('heading', { name: 'Otra ayuda.' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText(/Comentario para corregir la propuesta/),
    ).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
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

  it('los modelos cambiados y la nota sobreviven al cambiar de pestaña y plegar', async () => {
    const user = userEvent.setup();
    const models = defaultModels();
    getRunMock.mockResolvedValue(helpDetails({ models }));
    const view = renderRun();
    await screen.findByRole('heading', { name: 'El modelo no está disponible.' });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const model = screen.getByLabelText('Modelo para implementar');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'glm-5' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'opencode-go/glm-5');
    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Resumen' }));

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    expect(screen.getByLabelText('Modelo para implementar')).toHaveValue(
      'opencode-go/glm-5',
    );
    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(retryRunMock).toHaveBeenCalledWith(
      'r1',
      {
        drafter: { cli: 'claude', model: 'claude-opus-5-6' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: { cli: 'opencode', model: 'opencode-go/glm-5' },
        escalation: null,
      },
      null,
    );
    view.unmount();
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

  it('muestra rama, órdenes entrecomilladas, qué cambió y uso en tabla con desconocido y total', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: deliveredRun(), working: false }),
    );
    renderRun();
    expect(
      await screen.findByRole('heading', {
        name: 'La rama está en tu repositorio',
      }),
    ).toBeInTheDocument();
    expect(screen.getAllByText('harness/r1').length).toBeGreaterThanOrEqual(1);
    expect(
      screen.getByText(/rama activa y los archivos del repositorio no han cambiado/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Nada se sube ni se fusiona sin que lo pidas\./),
    ).toBeInTheDocument();
    expect(screen.queryByText(/No se hace push ni merge/)).not.toBeInTheDocument();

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

    expect(screen.getByText('src/envio.ts')).toBeInTheDocument();
    expect(screen.getByText(/renombrado desde viejo\.ts/)).toBeInTheDocument();
    const table = screen.getByRole('table');
    expect(table.textContent).toContain('claude-opus-5-6');
    expect(table.textContent).toContain('desconocido');
    expect(table.textContent).toContain('0,0042 USD');
    expect(table.textContent).toContain('No terminada');
    expect(
      screen.getByText('Coste total: 0,0042 USD (1 llamada sin coste informado)'),
    ).toBeInTheDocument();
    expect(screen.getByText('Entregada')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Copiar órdenes' }),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Descartar' })).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Pausar' })).not.toBeInTheDocument();
  });

  it('en la entrega muestra la prueba de reproducción', async () => {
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
      await screen.findByRole('heading', {
        name: 'La prueba de que está arreglado',
      }),
    ).toBeInTheDocument();
    expect(screen.getByText('Antes fallaba')).toBeInTheDocument();
    expect(screen.getByText('Ahora pasa')).toBeInTheDocument();
    expect(
      screen.getAllByText('fallo anterior: esperaba 5 y llegó 0').length,
    ).toBeGreaterThanOrEqual(1);
    const proof = screen
      .getByRole('heading', { name: 'La prueba de que está arreglado' })
      .closest('section')!;
    expect(within(proof).getByText('Correcta')).toBeInTheDocument();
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
    await screen.findByRole('heading', {
      name: 'La rama está en tu repositorio',
    });

    await user.click(screen.getByRole('button', { name: 'Copiar órdenes' }));
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(await screen.findByRole('button', { name: 'Órdenes copiadas' })).toBeInTheDocument();
    expect(writeText.mock.calls[0][0]).toContain('git -C');

    await user.click(screen.getByRole('button', { name: 'Órdenes copiadas' }));
    expect(
      await screen.findByText(/No se pudieron copiar las órdenes/),
    ).toBeInTheDocument();
    expect(document.querySelector('pre.commands')?.textContent).toContain('git -C');
  });

  const origin = {
    name: 'origin',
    url: 'https://github.com/equipo/proyecto.git',
  };
  const upstream = {
    name: 'upstream',
    url: 'git@github.com:otro/proyecto.git',
  };

  it('pide los remotos una vez al ver la entrega y permite subir a origin al refrescar', async () => {
    const user = userEvent.setup();
    const unpushed = deliveredRun();
    const pushed = deliveredRun({
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:05:00Z',
        links: {
          branch: 'https://gitlab.com/equipo/proyecto/-/tree/harness/r1',
          pullRequest:
            'https://gitlab.com/equipo/proyecto/-/merge_requests/new?merge_request%5Bsource_branch%5D=harness%2Fr1',
        },
      },
    });
    const pending = deferred<void>();
    pushRunMock.mockReturnValueOnce(pending.promise);
    pushTargetsMock.mockResolvedValueOnce([origin, upstream]);
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run: unpushed, working: false }))
      .mockResolvedValue(makeRunDetails({ run: pushed, working: false }));

    renderRun();
    expect(
      await screen.findByText('¿Subo también la rama?'),
    ).toBeInTheDocument();
    expect(pushTargetsMock).toHaveBeenCalledTimes(1);
    expect(pushTargetsMock).toHaveBeenCalledWith('r1');
    expect(screen.getByLabelText('Remoto')).toHaveValue('origin');

    await user.click(screen.getByRole('button', { name: 'Subir rama' }));
    expect(pushRunMock).toHaveBeenCalledWith('r1', 'origin', false);
    expect(
      await screen.findByText('Subiendo la rama…'),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Subir rama' })).toBeDisabled();
    expect(
      document.querySelector('footer.decision-bar'),
    ).toHaveClass('tone-done');

    await act(async () => {
      pending.resolve(undefined);
    });
    expect(await screen.findByText('Rama subida')).toBeInTheDocument();
    expect(screen.getByText('harness/r1 en origin')).toBeInTheDocument();
    await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(2));
    expect(pushTargetsMock).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Ver la rama' }));
    expect(openPushedMock).toHaveBeenCalledWith('r1', 'branch');
    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    expect(openPushedMock).toHaveBeenLastCalledWith('r1', 'pullRequest');
  });

  it('un fallo al leer los remotos deja la barra como hoy, sin aviso de error', async () => {
    pushTargetsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer los remotos.',
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: deliveredRun(), working: false }),
    );

    renderRun();
    expect(await screen.findByText('Entregada')).toBeInTheDocument();
    expect(document.querySelector('.decision-note')?.textContent).toBe(
      'harness/r1',
    );
    expect(pushTargetsMock).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Subir rama' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Copiar órdenes' }),
    ).toBeInTheDocument();
  });

  it('al fallar la subida muestra el aviso, el detalle de git y permite reintentar sin volver a pedir remotos', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValueOnce([upstream, origin]);
    pushRunMock
      .mockRejectedValueOnce({
        code: 'other',
        message:
          'No se ha podido conectar con «origin».\nfatal: unable to access\nsegunda línea',
      })
      .mockResolvedValueOnce(undefined);
    const unpushed = deliveredRun();
    const pushed = deliveredRun({
      pushed: {
        remote: 'upstream',
        commit: 'abc123',
        at: '2026-12-24T10:05:00Z',
        links: null,
      },
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run: unpushed, working: false }))
      .mockResolvedValue(makeRunDetails({ run: pushed, working: false }));

    renderRun();
    expect(
      await screen.findByText('¿Subo también la rama?'),
    ).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText('Remoto'), 'upstream');
    await user.click(screen.getByRole('button', { name: 'Subir rama' }));

    expect(
      await screen.findByRole('alert'),
    ).toHaveTextContent('No se ha podido conectar con «origin».');
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('Detalle de git');
    expect(alert.querySelector('pre')?.textContent).toBe(
      'fatal: unable to access\nsegunda línea',
    );
    expect(screen.getByText('¿Subo también la rama?')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Subir rama' })).not.toBeInTheDocument();
    expect(pushTargetsMock).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(pushRunMock).toHaveBeenLastCalledWith('r1', 'upstream', false);
    expect(await screen.findByText('Rama subida')).toBeInTheDocument();
    expect(screen.getByText('harness/r1 en upstream')).toBeInTheDocument();
    expect(pushTargetsMock).toHaveBeenCalledTimes(1);
  });

  it('al volver a una entrega que ya está subiendo lo refleja, desactiva Subir rama y refresca al terminar', async () => {
    vi.useFakeTimers();
    pushTargetsMock.mockResolvedValue([origin]);
    const pushing = makeRunDetails({
      run: deliveredRun(),
      working: false,
      pushing: true,
    });
    const pushed = makeRunDetails({
      run: deliveredRun({
        pushed: {
          remote: 'origin',
          commit: 'abc123',
          at: '2026-12-24T10:05:00Z',
          links: null,
        },
      }),
      working: false,
      pushing: false,
    });
    getRunMock
      .mockResolvedValueOnce(pushing)
      .mockResolvedValue(pushed);

    renderRun();
    await flushMicrotasks();
    expect(
      screen.getByText('Subiendo la rama…'),
    ).toBeInTheDocument();
    const push = screen.getByRole('button', { name: 'Subir rama' });
    expect(push).toBeDisabled();
    fireEvent.click(push);
    await flushMicrotasks();
    expect(pushRunMock).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.getByText('Rama subida')).toBeInTheDocument();
    expect(screen.getByText('harness/r1 en origin')).toBeInTheDocument();
  });

  it('una respuesta tardía de remotos de otra ejecución no cambia la visible', async () => {
    const lateRemotes = deferred<{ name: string; url: string }[]>();
    pushTargetsMock.mockImplementation((id: string) => {
      if (id === 'r1') return lateRemotes.promise;
      return Promise.resolve([origin]);
    });
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') {
        return Promise.resolve(
          makeRunDetails({ run: deliveredRun(), working: false }),
        );
      }
      return Promise.resolve(
        makeRunDetails({
          run: deliveredRun({ id: 'r2' }),
          working: false,
        }),
      );
    });

    const view = renderRun({ runId: 'r1' });
    expect(await screen.findByText('Entregada')).toBeInTheDocument();
    expect(pushTargetsMock).toHaveBeenCalledWith('r1');

    await view.rerender({ runId: 'r2' });
    expect(
      await screen.findByText(
        'harness/r2 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();

    await act(async () => {
      lateRemotes.resolve([upstream]);
      await Promise.resolve();
    });
    expect(
      screen.getByText(
        'harness/r2 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/upstream/)).not.toBeInTheDocument();
  });

  it('una subida de otra ejecución no cambia la visible ni refresca la actual', async () => {
    const user = userEvent.setup();
    const pending = deferred<void>();
    pushRunMock.mockReturnValueOnce(pending.promise);
    pushTargetsMock.mockImplementation((id: string) =>
      Promise.resolve(id === 'r1' ? [origin] : []),
    );
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') {
        return Promise.resolve(
          makeRunDetails({ run: deliveredRun(), working: false }),
        );
      }
      return Promise.resolve(
        makeRunDetails({
          run: deliveredRun({ id: 'r2' }),
          working: false,
        }),
      );
    });

    const view = renderRun({ runId: 'r1' });
    expect(
      await screen.findByText('¿Subo también la rama?'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Subir rama' }));
    expect(pushRunMock).toHaveBeenCalledWith('r1', 'origin', false);

    await view.rerender({ runId: 'r2' });
    expect(await screen.findByText('Entregada')).toBeInTheDocument();
    const callsBefore = getRunMock.mock.calls.length;

    await act(async () => {
      pending.resolve(undefined);
      await Promise.resolve();
    });
    expect(screen.getByText('Entregada')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledTimes(callsBefore);
  });

  it('Copiar órdenes funciona al preguntar, subiendo, tras fallo y tras subir', async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText },
    });

    const scenarios: {
      details: RunDetails;
      remotes: typeof origin[];
      prepare?: () => void;
    }[] = [
      {
        details: makeRunDetails({ run: deliveredRun(), working: false }),
        remotes: [origin],
      },
      {
        details: makeRunDetails({
          run: deliveredRun(),
          working: false,
          pushing: true,
        }),
        remotes: [origin],
      },
      {
        details: makeRunDetails({ run: deliveredRun(), working: false }),
        remotes: [origin],
        prepare: () => {
          pushRunMock.mockRejectedValueOnce({
            code: 'other',
            message: 'No se ha podido subir la rama.',
          });
        },
      },
      {
        details: makeRunDetails({
          run: deliveredRun({
            pushed: {
              remote: 'origin',
              commit: 'abc123',
              at: '2026-12-24T10:05:00Z',
              links: null,
            },
          }),
          working: false,
        }),
        remotes: [],
      },
    ];

    for (const scenario of scenarios) {
      getRunMock.mockResolvedValueOnce(scenario.details);
      pushTargetsMock.mockResolvedValueOnce(scenario.remotes);
      scenario.prepare?.();
      const view = renderRun();
      await screen.findByRole('button', { name: 'Copiar órdenes' });
      if (scenario.prepare) {
        await user.click(screen.getByRole('button', { name: 'Subir rama' }));
        await screen.findByRole('button', { name: 'Reintentar' });
      }
      const before = writeText.mock.calls.length;
      await user.click(screen.getByRole('button', { name: 'Copiar órdenes' }));
      await waitFor(() =>
        expect(writeText.mock.calls.length).toBe(before + 1),
      );
      expect(writeText.mock.calls.at(-1)?.[0]).toContain('git -C');
      view.unmount();
    }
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
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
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
    expect(
      await screen.findByText('No se pudo consultar la ejecución.'),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Reintentar' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Implementa la tarea 1 de 1')).toBeInTheDocument();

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
    expect(
      await screen.findByText('No se pudieron leer los sucesos.'),
    ).toBeInTheDocument();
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
    expect(
      await screen.findByRole('heading', { name: 'Ejecución dos' }),
    ).toBeInTheDocument();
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
    expect(
      screen.getByRole('heading', { name: 'Ejecución dos' }),
    ).toBeInTheDocument();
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
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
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
    expect(
      await screen.findByRole('heading', { name: `Petición ${payload}` }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    const panel = screen.getByRole('tabpanel');
    expect(within(panel).getByText(`Suceso ${payload}`)).toBeInTheDocument();
    expect(within(panel).getByText(`Petición ${payload}`)).toBeInTheDocument();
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
    expect(
      await screen.findByRole('heading', { name: 'Recuperada' }),
    ).toBeInTheDocument();
  });
});

describe('RunView: identificación, foco y casos límite', () => {
  it('titula con la primera línea de la petición mientras no hay propuesta y muestra tipo, proyecto y hora', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-24T10:09:00Z'));
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          request: 'Primera línea\nSegunda línea',
          createdAt: '2026-12-24T10:00:00Z',
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    const first = renderRun({ projectName: 'Ariadna' });
    await flushMicrotasks();
    expect(
      screen.getByRole('heading', { level: 1, name: 'Primera línea' }),
    ).toBeInTheDocument();
    expect(first.container.querySelector('.run-meta')?.textContent).toBe(
      'Cambio en Ariadna desde main, pedido hace 9 minutos',
    );
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    const panel = screen.getByRole('tabpanel');
    expect(panel.textContent).toContain('Primera línea');
    expect(panel.textContent).toContain('Segunda línea');
    first.unmount();

    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          request: 'Otro bug',
          createdAt: '2026-12-24T10:00:00Z',
          kind: 'bug',
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    const second = renderRun({ projectName: 'Ariadna' });
    await flushMicrotasks();
    expect(
      screen.getByRole('heading', { level: 1, name: 'Otro bug' }),
    ).toBeInTheDocument();
    expect(second.container.querySelector('.run-meta')?.textContent).toBe(
      'Bug en Ariadna desde main, pedido hace 9 minutos',
    );
    second.unmount();
  });

  it('la propuesta recién redactada sustituye a la petición en el título', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          request: 'Petición larga',
          phase: { name: 'awaitingSpec' },
          change: makeChange(1, { title: 'Título de la propuesta' }),
        }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(
      makeSpecView({
        run: {
          request: 'Petición larga',
          phase: { name: 'awaitingSpec' },
          change: makeChange(1, { title: 'Título de la propuesta' }),
        },
      }),
    );
    renderRun();
    expect(
      await screen.findByRole('heading', {
        level: 1,
        name: 'Título de la propuesta',
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { level: 1, name: 'Petición larga' }),
    ).not.toBeInTheDocument();
  });

  it('al cambiar de pestaña se conserva el texto escrito en la barra', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ id: 'r1', phase: { name: 'awaitingSpec' } }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    renderRun();
    await screen.findByRole('button', { name: 'Pedir cambios' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, 'No lo pierdas');
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(
      screen.getByLabelText('Comentario para pedir cambios'),
    ).toHaveValue('No lo pierdas');
    fireEvent.click(screen.getByRole('tab', { name: 'Resumen' }));
    expect(
      screen.getByLabelText('Comentario para pedir cambios'),
    ).toHaveValue('No lo pierdas');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('No lo pierdas');
  });

  it('tras enviar una decisión con el foco en la barra enfoca el título de la barra nueva', async () => {
    const user = userEvent.setup();
    getRunMock
      .mockResolvedValueOnce(
        makeRunDetails({
          run: makeRun({
            id: 'r1',
            phase: { name: 'awaitingSpec' },
            change: makeChange(1),
          }),
          working: false,
        }),
      )
      .mockResolvedValue(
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
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    renderRun();
    const approve = await screen.findByRole('button', {
      name: 'Aprobar propuesta',
    });
    await user.click(approve);
    await waitFor(() => {
      const active = document.activeElement as HTMLElement | null;
      expect(active?.classList.contains('decision-title')).toBe(true);
      expect(active?.textContent).toContain('Redacta la propuesta');
    });
  });

  it('tras enviar una decisión con el foco fuera de la barra no mueve el foco', async () => {
    getRunMock
      .mockResolvedValueOnce(
        makeRunDetails({
          run: makeRun({
            id: 'r1',
            phase: { name: 'awaitingSpec' },
            change: makeChange(1),
          }),
          working: false,
        }),
      )
      .mockResolvedValue(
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
    approvalViewMock.mockResolvedValueOnce(makeSpecView());
    renderRun();
    const approve = await screen.findByRole('button', {
      name: 'Aprobar propuesta',
    });
    const tab = screen.getByRole('tab', { name: 'Resumen' });
    tab.focus();
    fireEvent.click(approve);
    await screen.findByText('Redacta la propuesta');
    expect(document.activeElement).toBe(tab);
  });

  it('muestra el diff no disponible cuando patch es null', async () => {
    const view = makeResultView({ patch: null });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: view.run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(view);
    renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    fireEvent.click(screen.getByRole('tab', { name: 'Cambios (1)' }));
    expect(screen.getByText('No hay diff disponible.')).toBeInTheDocument();
  });

  it('pulsar un archivo cambiado abre Cambios con ese archivo desplegado', async () => {
    const user = userEvent.setup();
    const specPath = 'openspec/cambio/specs/cambio/spec.md';
    const view = makeResultView({
      run: {
        result: makeResultSummary({
          files: [
            {
              path: specPath,
              status: 'modified',
              oldPath: null,
              onlyAdditions: false,
              binary: false,
            },
          ],
        }),
      },
      patch: [
        `diff --git a/${specPath} b/${specPath}`,
        `--- a/${specPath}`,
        `+++ b/${specPath}`,
        '@@ -1 +1 @@',
        '-vieja',
        '+nueva',
        '',
      ].join('\n'),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: view.run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(view);
    renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(screen.queryByText('+nueva')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: new RegExp(specPath.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')) }),
    );
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-cambios');
    const details = document.querySelector('details.diff-file');
    expect(details).toHaveAttribute('open');
    expect(screen.getByText('+nueva')).toBeInTheDocument();
  });

  it('el borrador del resultado sobrevive al cambiar de pestaña', async () => {
    const user = userEvent.setup();
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          phase: { name: 'awaitingResult' },
          change: makeChange(1),
          result: makeResultSummary(),
        }),
        working: false,
      }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView());
    renderRun();
    await screen.findByRole('button', { name: 'Pedir cambios' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para ajustar el código');
    await user.type(textarea, 'Ajusta el nombre');
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta el nombre');
    fireEvent.click(screen.getByRole('tab', { name: 'Resumen' }));
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta el nombre');
    expect(getRunDraft('r1', 'comment:adjustCode')).toBe('Ajusta el nombre');
  });

  it('lastError va encima del cuerpo salvo en pausa, que va en la barra', async () => {
    const run = makeRun({
      phase: { name: 'implementing', task: 0, attempt: 1 },
      change: makeChange(1),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false, lastError: 'Error de pausa.' }),
    );
    const first = renderRun();
    await screen.findByText('Se detuvo por un error');
    expect(first.container.querySelector('.run-errors')).toBeNull();
    expect(within(document.querySelector('.decision-bar') as HTMLElement).getByRole('alert')).toHaveTextContent(
      'Error de pausa.',
    );
    first.unmount();

    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: true, lastError: 'Error previo.' }),
    );
    const second = renderRun();
    await screen.findByText('Implementa la tarea 1 de 1');
    const errors = second.container.querySelector('.run-errors') as HTMLElement;
    expect(errors).not.toBeNull();
    expect(within(errors).getByText('Error previo.')).toBeInTheDocument();
  });

  it('un error de consulta se muestra en cualquier pestaña con Reintentar', async () => {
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
        message: 'Sin conexión.',
      })
      .mockResolvedValue(working);
    const view = renderRun();
    await flushMicrotasks();
    fireEvent.click(screen.getByRole('tab', { name: 'Registro' }));
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(await screen.findByText('Sin conexión.')).toBeInTheDocument();
    expect(screen.getByRole('tabpanel')).toHaveAttribute('id', 'panel-registro');
    fireEvent.click(screen.getByRole('button', { name: 'Reintentar' }));
    await flushMicrotasks();
    expect(screen.queryByText('Sin conexión.')).not.toBeInTheDocument();
    view.unmount();
  });

  it('muestra la pantalla completa, la rama en la cabecera y recorta los nombres largos con su title', async () => {
    const branch = 'feature/una-rama-de-partida-con-un-nombre-muy-largo';
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Petición rama larga',
          createdAt: '2026-12-24T10:00:00Z',
          project: makeConfig({ baseBranch: branch }),
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    const view = renderRun({ projectName: 'Ariadna' });
    await flushMicrotasks();
    const meta = view.container.querySelector('.run-meta') as HTMLElement;
    expect(meta).not.toBeNull();
    expect(meta.textContent).toContain(`Cambio en Ariadna desde ${branch}, pedido`);
    const branchEl = screen.getByTitle(branch);
    expect(branchEl).toHaveClass('run-branch');
    expect(branchEl).toHaveTextContent(branch);
    view.unmount();

    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/RunView.svelte'),
      'utf8',
    );
    expect(source).toContain('height: 100%');
    expect(source).toContain('min-height: 0');
    expect(source).toContain('overflow: hidden');
    expect(source).toContain('overflow-y: auto');
    expect(source).toContain('overflow-wrap: anywhere');
    expect(source).toContain('-webkit-line-clamp: 2');
    expect(source).toContain('@media (max-width: 759.98px)');
    expect(source).toContain('text-overflow: ellipsis');
    expect(source).toContain('white-space: nowrap');
  });
});

describe('RunView: tercer intento', () => {
  it.each([
    [
      { cli: 'claude' as const, model: 'claude-sonnet-5-6' },
      'Implementa la tarea 1 de 3. Con el modelo de refuerzo',
      'claude-sonnet-5-6 con Claude',
    ],
    [
      null,
      'Implementa la tarea 1 de 3. Tercer intento',
      'deepseek-v4.1-flash con OpenCode',
    ],
  ])('con refuerzo %o', async (escalation, title, note) => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          phase: { name: 'implementing', task: 0, attempt: 3 },
          change: makeChange(3),
          models: { ...defaultModels(), escalation },
        }),
        working: true,
      }),
    );
    const view = renderRun();
    await flushMicrotasks();

    expect(screen.getByText(title)).toBeInTheDocument();
    expect(screen.getByText(note)).toBeInTheDocument();
    view.unmount();
  });
});

describe('RunView: descartar hallazgos', () => {
  function reviewList(options: {
    aDismissed?: boolean;
    bDismissed?: boolean;
    aBlocking?: boolean;
    bBlocking?: boolean;
  } = {}): Review[] {
    return [
      {
        kind: 'design',
        round: 1,
        summary: 'Resumen de diseño',
        findings: [
          {
            blocking: options.aBlocking ?? false,
            quote: 'cita A',
            problem: 'problema A',
            suggestion: '',
            ...(options.aDismissed ? { dismissed: true } : {}),
          },
          {
            blocking: options.bBlocking ?? false,
            quote: 'cita B',
            problem: 'problema B',
            suggestion: '',
            ...(options.bDismissed ? { dismissed: true } : {}),
          },
        ],
      },
    ];
  }

  function specRun(reviews: Review[]): Run {
    return makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specReviews: reviews,
    });
  }

  it('descarta desde Revisión con target spec, enfoca el siguiente hallazgo y al no quedar enfoca Descartados', async () => {
    const user = userEvent.setup();
    const initial = specRun(
      reviewList({ aBlocking: true }),
    );
    const afterA = specRun(
      reviewList({ aDismissed: true, aBlocking: true }),
    );
    const afterBoth = specRun(
      reviewList({
        aDismissed: true,
        bDismissed: true,
        aBlocking: true,
      }),
    );
    const view0 = makeSpecView({ run: initial });
    const view1 = makeSpecView({ run: afterA });
    const view2 = makeSpecView({ run: afterBoth });
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: initial, working: false }),
    );
    approvalViewMock
      .mockResolvedValueOnce(view0)
      .mockResolvedValueOnce(view1)
      .mockResolvedValueOnce(view2);
    const pending = deferred<void>();
    dismissFindingsMock
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce(undefined);

    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(notice(view.container, 'blocking')).toHaveTextContent(
      'Hay 1 hallazgo bloqueante sin resolver en la última revisión.',
    );

    await user.click(screen.getByRole('tab', { name: 'Revisión (2)' }));
    const buttonA = screen.getByRole('button', {
      name: 'No es un problema: problema A',
    });
    const buttonB = screen.getByRole('button', {
      name: 'No es un problema: problema B',
    });
    await user.click(buttonA);

    expect(dismissFindingsMock).toHaveBeenNthCalledWith(
      1,
      'r1',
      'spec',
      [{ quote: 'cita A', problem: 'problema A' }],
      true,
    );
    expect(buttonA).toBeDisabled();
    expect(buttonB).toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeDisabled();

    pending.resolve();
    await waitFor(() =>
      expect(
        screen.getByRole('tab', { name: 'Revisión (1)' }),
      ).toBeInTheDocument(),
    );
    expect(approvalViewMock).toHaveBeenCalledTimes(2);
    expect(
      view.container.querySelector('[data-notice="blocking"]'),
    ).toBeNull();
    expect(screen.getByText('Descartados (1)')).toBeInTheDocument();
    const details = document.querySelector<HTMLElement>(
      'details.dismissed-findings',
    )!;
    expect(details).not.toHaveAttribute('open');
    expect(within(details).getByText('problema A')).toBeInTheDocument();
    const next = screen.getByRole('button', {
      name: 'No es un problema: problema B',
    });
    await waitFor(() => expect(next).toHaveFocus());

    await user.click(next);
    await waitFor(() => expect(dismissFindingsMock).toHaveBeenCalledTimes(2));
    expect(dismissFindingsMock).toHaveBeenNthCalledWith(
      2,
      'r1',
      'spec',
      [{ quote: 'cita B', problem: 'problema B' }],
      true,
    );
    await waitFor(() =>
      expect(
        screen.getByRole('tab', { name: 'Revisión (0)' }),
      ).toBeInTheDocument(),
    );
    expect(screen.getByText('Sin hallazgos pendientes.')).toBeInTheDocument();
    const summary = screen.getByText('Descartados (2)');
    await waitFor(() => expect(summary).toHaveFocus());
    view.unmount();
  });

  it('desde Pedir cambios envía target diff, conserva el comentario y no ofrece botones en la revisión de la propuesta', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      diffReviews: [
        {
          kind: 'diff',
          round: 1,
          summary: 'Revisión del código',
          findings: [
            {
              blocking: false,
              quote: 'cita',
              problem: 'problema del código',
              suggestion: '',
            },
          ],
        },
      ],
    });
    const dismissedRun = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      diffReviews: [
        {
          kind: 'diff',
          round: 1,
          summary: 'Revisión del código',
          findings: [
            {
              blocking: false,
              quote: 'cita',
              problem: 'problema del código',
              suggestion: '',
              dismissed: true,
            },
          ],
        },
      ],
    });
    getRunMock.mockResolvedValue(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock
      .mockResolvedValueOnce(makeResultView({ run }))
      .mockResolvedValueOnce(makeResultView({ run: dismissedRun }));

    const view = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Ajusta el código',
    );
    await user.click(
      screen.getByRole('button', {
        name: 'No es un problema: problema del código',
      }),
    );

    expect(dismissFindingsMock).toHaveBeenCalledWith(
      'r1',
      'diff',
      [{ quote: 'cita', problem: 'problema del código' }],
      true,
    );
    await waitFor(() => expect(approvalViewMock).toHaveBeenCalledTimes(2));
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta el código');
    expect(
      screen.queryByRole('button', {
        name: 'No es un problema: problema del código',
      }),
    ).toBeNull();
    view.unmount();
  });

  it('en awaitingResult no ofrece descartar las revisiones de la propuesta', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      diffReviews: [],
      specReviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Revisión de la propuesta',
          findings: [
            {
              blocking: false,
              quote: 'cita',
              problem: 'problema de la propuesta',
              suggestion: '',
            },
          ],
        },
      ],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));

    renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    await user.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(screen.getByText('problema de la propuesta')).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /No es un problema:/ }),
    ).not.toBeInTheDocument();
  });

  it('recuento y aviso de bloqueantes excluyen los descartados', async () => {
    const run = specRun(
      reviewList({
        aDismissed: true,
        aBlocking: true,
        bBlocking: true,
      }),
    );
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));

    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(
      screen.getByRole('tab', { name: 'Revisión (1)' }),
    ).toBeInTheDocument();
    const blocking = notice(view.container, 'blocking');
    expect(blocking).toHaveTextContent(
      'Hay 1 hallazgo bloqueante sin resolver en la última revisión.',
    );
    expect(within(blocking).getByText('problema B')).toBeInTheDocument();
    expect(within(blocking).queryByText('problema A')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(screen.getByText('Descartados (1)')).toBeInTheDocument();
  });

  it('un error del comando se muestra en la barra y deja reintentar', async () => {
    const user = userEvent.setup();
    const run = specRun(reviewList());
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    dismissFindingsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo descartar.',
    });

    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    await user.click(screen.getByRole('tab', { name: 'Revisión (2)' }));
    await user.click(
      screen.getByRole('button', {
        name: 'No es un problema: problema A',
      }),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo descartar.',
    );
    expect(approvalViewMock).toHaveBeenCalledTimes(1);
    expect(
      screen.getByRole('button', {
        name: 'No es un problema: problema A',
      }),
    ).not.toBeDisabled();
    expect(
      screen.getByRole('tab', { name: 'Revisión (2)' }),
    ).toBeInTheDocument();
    expect(view.container.querySelector('[data-notice="blocking"]')).toBeNull();
  });

  it('una ejecución entregada muestra los descartados sin botones', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'delivered' },
      change: makeChange(0),
      result: makeResultSummary(),
      specReviews: reviewList({
        aDismissed: true,
        bBlocking: true,
      }),
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );

    renderRun();
    await screen.findByRole('button', { name: 'Copiar órdenes' });
    await user.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(screen.getByText('problema B')).toBeInTheDocument();
    expect(screen.getByText('Descartados (1)')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /No es un problema:/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Deshacer/ })).toBeNull();
  });
});

describe('RunView: propuesta sin revisar', () => {
  function outdatedReview(): Review {
    return {
      kind: 'design',
      round: 1,
      summary: 'Resumen de la revisión anterior',
      findings: [
        {
          blocking: true,
          quote: 'cita',
          problem: 'problema grave',
          suggestion: '',
        },
      ],
    };
  }

  it('avisa de que nadie la ha revisado y ofrece Revisarla ahora como botón secundario', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    const approve = await screen.findByRole('button', {
      name: 'Aprobar propuesta',
    });

    const unreviewed = notice(view.container, 'unreviewed');
    expect(unreviewed).toHaveTextContent(
      'Nadie ha revisado esta versión de la propuesta.',
    );
    expect(unreviewed).toHaveClass('bar-notice', 'warning');
    expect(unreviewed).toHaveAttribute('role', 'status');
    const review = screen.getByRole('button', { name: 'Revisarla ahora' });
    expect(review).not.toHaveClass('turn');
    expect(approve).toHaveClass('turn');
  });

  it('sin specUnreviewed no muestra el aviso, el botón ni el aviso de versión anterior', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specReviews: [outdatedReview()],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });

    expect(view.container.querySelector('[data-notice="unreviewed"]')).toBeNull();
    expect(
      screen.queryByRole('button', { name: 'Revisarla ahora' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(
      screen.queryByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).not.toBeInTheDocument();
  });

  it('con specUnreviewed marca como anteriores las revisiones de la propuesta, también tras aprobar, pero no las del resultado', async () => {
    const user = userEvent.setup();
    const specOnly = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specReviews: [outdatedReview()],
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: specOnly, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: specOnly }));
    const first = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    await user.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(
      screen.getByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    const afterApproval = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      specReviews: [outdatedReview()],
      diffReviews: [],
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: afterApproval, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run: afterApproval }));
    const second = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    await user.click(screen.getByRole('tab', { name: 'Revisión (1)' }));
    expect(
      screen.getByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).toBeInTheDocument();
    second.unmount();

    const withDiff = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      specReviews: [outdatedReview()],
      diffReviews: [
        {
          kind: 'diff',
          round: 1,
          summary: 'Revisión del código',
          findings: [],
        },
      ],
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: withDiff, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run: withDiff }));
    renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    await user.click(screen.getByRole('tab', { name: /Revisión/ }));
    expect(screen.getByText('Revisión del código')).toBeInTheDocument();
    expect(
      screen.queryByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).not.toBeInTheDocument();
  });

  it('con specUnreviewed el aviso de bloqueantes de la propuesta usa el final de versión anterior en singular y plural', async () => {
    const one = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
      specReviews: [outdatedReview()],
    });
    getRunMock.mockResolvedValueOnce(makeRunDetails({ run: one, working: false }));
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: one }));
    const first = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(notice(first.container, 'blocking')).toHaveTextContent(
      'Hay 1 hallazgo bloqueante sin resolver en la última revisión, que es de una versión anterior.',
    );
    first.unmount();

    const twoReview = outdatedReview();
    twoReview.findings.push({
      blocking: true,
      quote: 'cita 2',
      problem: 'otro grave',
      suggestion: '',
    });
    const two = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
      specReviews: [twoReview],
    });
    getRunMock.mockResolvedValueOnce(makeRunDetails({ run: two, working: false }));
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run: two }));
    const second = renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(notice(second.container, 'blocking')).toHaveTextContent(
      'Hay 2 hallazgos bloqueantes sin resolver en la última revisión, que es de una versión anterior.',
    );
    second.unmount();

    const result = makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary(),
      specUnreviewed: true,
      diffReviews: [outdatedReview()],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run: result, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run: result }));
    const third = renderRun();
    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(notice(third.container, 'blocking')).toHaveTextContent(
      'Hay 1 hallazgo bloqueante sin resolver en la última revisión.',
    );
    expect(
      notice(third.container, 'blocking').textContent,
    ).not.toContain('versión anterior');
    expect(third.container.querySelector('[data-notice="unreviewed"]')).toBeNull();
  });

  it('Revisarla ahora llama a decide_run con review y el árbol, y espera desactivando los botones', async () => {
    const user = userEvent.setup();
    const pending = deferred<void>();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run, working: false }))
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    decideRunMock.mockReturnValueOnce(pending.promise);
    renderRun();
    const review = await screen.findByRole('button', {
      name: 'Revisarla ahora',
    });
    await user.click(review);

    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'review',
      tree: 'arbol-spec',
    });
    expect(review).toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeDisabled();

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(
      await screen.findByText('Redacta la propuesta'),
    ).toBeInTheDocument();
  });

  it('Revisarla ahora con stale recarga la vista, avisa y no repite la petición', async () => {
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    const first = makeSpecView({ tree: 'arbol-viejo', run });
    const second = makeSpecView({ tree: 'arbol-nuevo', run });
    approvalViewMock
      .mockResolvedValueOnce(first)
      .mockResolvedValueOnce(second);
    decideRunMock.mockRejectedValueOnce({
      code: 'stale',
      message: 'Cambió la propuesta.',
    });
    const view = renderRun();
    const review = await screen.findByRole('button', {
      name: 'Revisarla ahora',
    });
    fireEvent.click(review);
    await waitFor(() => expect(approvalViewMock).toHaveBeenCalledTimes(2));

    expect(notice(view.container, 'stale')).toHaveTextContent(
      'El contenido ha cambiado desde que se mostró. Se ha cargado la versión actual; revísala y vuelve a decidir.',
    );
    expect(decideRunMock).toHaveBeenCalledTimes(1);
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'review',
      tree: 'arbol-viejo',
    });
    const again = await screen.findByRole('button', {
      name: 'Revisarla ahora',
    });
    expect(again).not.toBeDisabled();
  });

  it('Revisarla ahora muestra el error de la acción y permite reintentar', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    decideRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Otra acción está en marcha.',
    });
    renderRun();
    const review = await screen.findByRole('button', {
      name: 'Revisarla ahora',
    });
    await user.click(review);
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Otra acción está en marcha.',
    );
    expect(review).not.toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
  });

  it('Pedir cambios con la casilla marcada manda skipReview true', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run, working: false }))
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia el formato',
    );
    await user.click(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(decideRunMock).toHaveBeenCalledWith('r1', {
        kind: 'requestChanges',
        tree: 'arbol-spec',
        comment: 'Cambia el formato',
        scope: 'spec',
        skipReview: true,
      }),
    );
  });

  it('Pedir cambios sin la casilla marcada omite skipReview', async () => {
    const user = userEvent.setup();
    const run = makeRun({
      id: 'r1',
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      specUnreviewed: true,
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run, working: false }))
      .mockResolvedValue(
        makeRunDetails({
          run: makeRun({ id: 'r1', phase: { name: 'drafting' } }),
          working: true,
          workingSince: '2026-12-24T10:00:00Z',
        }),
      );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    renderRun();
    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia el formato',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() => expect(decideRunMock).toHaveBeenCalledTimes(1));
    expect(decideRunMock).toHaveBeenCalledWith('r1', {
      kind: 'requestChanges',
      tree: 'arbol-spec',
      comment: 'Cambia el formato',
      scope: 'spec',
    });
    expect(decideRunMock.mock.calls[0][1]).not.toHaveProperty('skipReview');
  });
});

describe('RunView: pull request en GitHub', () => {
  const githubRemote = {
    name: 'origin',
    url: 'https://github.com/equipo/proyecto.git',
  };

  function githubRun(overrides: Partial<Run> = {}): Run {
    return makeRun({
      id: 'r1',
      phase: { name: 'delivered' },
      project: makeConfig({ repo: '/tmp/proyecto', baseBranch: 'main' }),
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://github.com/equipo/proyecto/tree/harness/r1',
          pullRequest:
            'https://github.com/equipo/proyecto/compare/main...harness/r1',
        },
      },
      ...overrides,
    });
  }

  function makePr(overrides: Partial<PullRequestInfo> = {}): PullRequestInfo {
    return {
      number: 7,
      url: 'https://github.com/equipo/proyecto/pull/7',
      state: 'open',
      draft: false,
      review: 'approved',
      checks: { passed: 3, pending: 1, failed: [] },
      repo: 'equipo/proyecto',
      checkedAt: '2026-12-24T10:10:00Z',
      ...overrides,
    };
  }

  it('pide el borrador al pulsar, crea con el texto editado y recarga la ejecución', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    const saved = githubRun({ pullRequest: makePr({ number: 8 }) });
    getRunMock
      .mockResolvedValueOnce(
        makeRunDetails({ run: githubRun(), working: false }),
      )
      .mockResolvedValue(makeRunDetails({ run: saved, working: false }));
    pullRequestDraftMock.mockResolvedValueOnce({
      title: 'Título propuesto',
      body: 'Cuerpo propuesto',
      repo: 'equipo/proyecto',
      base: 'main',
      head: 'harness/r1',
      problem: null,
    });

    renderRun();
    const open = await screen.findByRole('button', {
      name: 'Crear pull request',
    });
    expect(pullRequestDraftMock).not.toHaveBeenCalled();

    await user.click(open);
    expect(pullRequestDraftMock).toHaveBeenCalledTimes(1);
    expect(pullRequestDraftMock).toHaveBeenCalledWith('r1');
    const title = await screen.findByLabelText('Título');
    expect(title).toHaveValue('Título propuesto');
    const body = screen.getByLabelText('Descripción');
    expect(body).toHaveValue('Cuerpo propuesto');
    expect(
      screen.getByText(
        'Se publicará en equipo/proyecto, de harness/r1 a main, con tu sesión de GitHub.',
      ),
    ).toBeInTheDocument();

    await user.clear(title);
    await user.type(title, 'Título editado');
    await user.clear(body);
    await user.type(body, 'Cuerpo editado');
    await user.click(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    );
    await user.click(screen.getByRole('button', { name: 'Crear' }));

    await waitFor(() =>
      expect(createPullRequestMock).toHaveBeenCalledWith(
        'r1',
        'Título editado',
        'Cuerpo editado',
        true,
      ),
    );
    await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(2));
    expect(await screen.findByText('Pull request #8')).toBeInTheDocument();
    expect(
      screen.queryByLabelText('Título'),
    ).not.toBeInTheDocument();
    expect(refreshPullRequestMock).not.toHaveBeenCalled();
  });

  it('muestra el error de gh al fallar el borrador con Detalle de gh y abrir en el navegador', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: githubRun(), working: false }),
    );
    pullRequestDraftMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo pedir el borrador.\nfatal: gh falló',
    });

    renderRun();
    await user.click(
      await screen.findByRole('button', { name: 'Crear pull request' }),
    );
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se pudo pedir el borrador.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('fatal: gh falló');
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Abrir en el navegador' }),
    );
    expect(openPushedMock).toHaveBeenCalledWith('r1', 'pullRequest');
  });

  it('si falla al crear conserva el texto, muestra Detalle de gh y permite reintentar', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: githubRun(), working: false }),
    );
    createPullRequestMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo crear la pull request.\ngh: sin sesión',
    });

    renderRun();
    await user.click(
      await screen.findByRole('button', { name: 'Crear pull request' }),
    );
    const title = await screen.findByLabelText('Título');
    await user.type(title, ' editado');
    await user.click(screen.getByRole('button', { name: 'Crear' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se pudo crear la pull request.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('gh: sin sesión');
    expect(screen.getByLabelText('Título')).toHaveValue(
      'Añadir envío gratis editado',
    );
    expect(screen.getByRole('button', { name: 'Crear' })).not.toBeDisabled();
    await user.click(
      screen.getByRole('button', { name: 'Abrir en el navegador' }),
    );
    expect(openPushedMock).toHaveBeenCalledWith('r1', 'pullRequest');
  });

  it('al abrir una pull request abierta la actualiza una sola vez en silencio', async () => {
    const user = userEvent.setup();
    const first = githubRun({ pullRequest: makePr() });
    const second = githubRun({
      pullRequest: makePr({
        checks: { passed: 4, pending: 0, failed: [] },
        checkedAt: '2026-12-24T10:11:00Z',
      }),
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run: first, working: false }))
      .mockResolvedValue(makeRunDetails({ run: second, working: false }));

    renderRun();
    expect(await screen.findByText('Pull request #7')).toBeInTheDocument();
    await waitFor(() =>
      expect(refreshPullRequestMock).toHaveBeenCalledTimes(1),
    );
    expect(refreshPullRequestMock).toHaveBeenCalledWith('r1');
    await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByText(
        'Abierta · 4 comprobaciones pasan · Aprobada',
      ),
    ).toBeInTheDocument();
    await flushMicrotasks();
    expect(refreshPullRequestMock).toHaveBeenCalledTimes(1);
    expect(getRunMock).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Abrir en GitHub' }));
    expect(openPushedMock).toHaveBeenCalledWith('r1', 'pullRequest');
  });

  it('si falla la actualización automática no muestra el error ni recarga', async () => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: githubRun({ pullRequest: makePr() }),
        working: false,
      }),
    );
    refreshPullRequestMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo actualizar.\nfatal: sin red',
    });

    renderRun();
    expect(await screen.findByText('Pull request #7')).toBeInTheDocument();
    await waitFor(() =>
      expect(refreshPullRequestMock).toHaveBeenCalledTimes(1),
    );
    await flushMicrotasks();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.queryByText('Detalle de gh')).not.toBeInTheDocument();
    expect(screen.getByText(/Abierta/)).toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledTimes(1);
  });

  it('no actualiza sola una pull request cerrada, fusionada o inexistente', async () => {
    const scenarios: Run[] = [
      githubRun({
        pullRequest: makePr({
          state: 'closed',
          review: null,
          checks: { passed: 0, pending: 0, failed: [] },
        }),
      }),
      githubRun({
        pullRequest: makePr({
          state: 'merged',
          review: null,
          checks: { passed: 0, pending: 0, failed: [] },
        }),
      }),
      githubRun(),
    ];
    for (const run of scenarios) {
      getRunMock.mockReset();
      getRunMock.mockResolvedValue(
        makeRunDetails({ run, working: false }),
      );
      refreshPullRequestMock.mockClear();
      const view = renderRun();
      await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(1));
      await flushMicrotasks();
      expect(refreshPullRequestMock).not.toHaveBeenCalled();
      view.unmount();
    }
  });

  it('Actualizar manual muestra el error de gh, conserva el estado y recarga al reintentar', async () => {
    const user = userEvent.setup();
    const closed = githubRun({
      pullRequest: makePr({
        state: 'closed',
        review: null,
        checks: { passed: 0, pending: 0, failed: [] },
      }),
    });
    const merged = githubRun({
      pullRequest: makePr({
        state: 'merged',
        review: null,
        checks: { passed: 0, pending: 0, failed: [] },
      }),
    });
    getRunMock
      .mockResolvedValueOnce(makeRunDetails({ run: closed, working: false }))
      .mockResolvedValue(makeRunDetails({ run: merged, working: false }));
    refreshPullRequestMock
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se pudo actualizar.\nfatal: gh sin sesión',
      })
      .mockResolvedValueOnce(undefined);

    renderRun();
    expect(await screen.findByText('Cerrada')).toBeInTheDocument();
    const update = screen.getByRole('button', { name: 'Actualizar' });
    expect(refreshPullRequestMock).not.toHaveBeenCalled();

    await user.click(update);
    await waitFor(() =>
      expect(refreshPullRequestMock).toHaveBeenCalledTimes(1),
    );
    expect(refreshPullRequestMock).toHaveBeenLastCalledWith('r1');
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se pudo actualizar.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('fatal: gh sin sesión');
    expect(screen.getByText('Cerrada')).toBeInTheDocument();
    expect(update).not.toBeDisabled();
    expect(getRunMock).toHaveBeenCalledTimes(1);

    await user.click(update);
    await waitFor(() =>
      expect(refreshPullRequestMock).toHaveBeenCalledTimes(2),
    );
    await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(2));
    expect(await screen.findByText('Fusionada')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('una actualización automática tardía de otra ejecución no afecta a la nueva', async () => {
    const pending = deferred<void>();
    refreshPullRequestMock.mockReturnValueOnce(pending.promise);
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') {
        return Promise.resolve(
          makeRunDetails({
            run: githubRun({ id: 'r1', pullRequest: makePr() }),
            working: false,
          }),
        );
      }
      return Promise.resolve(
        makeRunDetails({ run: githubRun({ id: 'r2' }), working: false }),
      );
    });

    const view = renderRun({ runId: 'r1' });
    expect(await screen.findByText('Pull request #7')).toBeInTheDocument();
    await waitFor(() =>
      expect(refreshPullRequestMock).toHaveBeenCalledWith('r1'),
    );
    await view.rerender({ runId: 'r2' });
    expect(
      await screen.findByRole('button', { name: 'Crear pull request' }),
    ).toBeInTheDocument();
    const callsBefore = getRunMock.mock.calls.length;

    pending.resolve(undefined);
    await flushMicrotasks();
    expect(getRunMock).toHaveBeenCalledTimes(callsBefore);
    expect(
      screen.getByRole('button', { name: 'Crear pull request' }),
    ).toBeInTheDocument();
    expect(screen.queryByText('Pull request #7')).not.toBeInTheDocument();
  });
});

describe('RunView: ayuda tras fallo de comprobaciones', () => {
  function failedAttemptDetails(options: {
    detail?: string;
    lastFailure?: string | null;
    checks?: Run['project']['checks'];
    tokenLimit?: boolean;
  } = {}): RunDetails {
    const detail = options.detail ?? 'formato:\nDiff in src/lib.rs';
    const lastFailure =
      options.lastFailure === undefined ? detail : options.lastFailure;
    return makeRunDetails({
      run: makeRun({
        id: 'r1',
        phase: { name: 'needsHelp' },
        project: makeConfig({
          checks: options.checks ?? [
            { name: 'formato', command: 'cargo fmt --all --check' },
          ],
        }),
        change: makeChange(1, {
          tasks: [
            {
              title: 'Tarea 1',
              instructions: 'Instrucciones de la tarea 1',
              files: ['src/t1.ts'],
              commit: null,
              lastFailure,
            },
          ],
        }),
        help: {
          reason: 'La tarea 1 falló en el segundo intento',
          detail,
          resumePhase: { name: 'implementing', task: 0, attempt: 1 },
          tokenLimit: options.tokenLimit === true,
        },
      }),
      working: false,
    });
  }

  it('conserva lo hecho y propone añadir el arreglo de las comprobaciones que fallan', async () => {
    getRunMock.mockResolvedValueOnce(
      failedAttemptDetails({
        checks: [
          { name: 'formato', command: 'cargo fmt --all --check' },
          {
            name: 'ui',
            command: 'cd ui && npx prettier --check .',
          },
          {
            name: 'estilo',
            command: 'black --check .',
            fix: 'black --quiet .',
          },
          { name: 'tests', command: 'cargo test' },
        ],
        detail:
          'formato:\nDiff in src/lib.rs\n\nui:\n[error] .\n\nestilo:\nmal\n\ntests:\nfallo',
      }),
    );

    renderRun();

    expect(
      await screen.findByText('Se conserva lo hecho en esta tarea.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'La app puede arreglar «formato» sin agente: añade «cargo fmt --all» en Configuración, en esa comprobación, y pulsa Reintentar.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'La app puede arreglar «ui» sin agente: añade «cd ui && npx prettier --write .» en Configuración, en esa comprobación, y pulsa Reintentar.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(/^La app puede arreglar/),
    ).toHaveLength(2);
  });

  it('solo reconoce el nombre que ocupa una línea exacta con dos puntos', async () => {
    getRunMock.mockResolvedValueOnce(
      failedAttemptDetails({
        checks: [
          { name: 'formato', command: 'cargo fmt --all --check' },
          { name: 'otro', command: 'cargo fmt --all --check' },
        ],
        detail:
          'formato: hay diff\n\notro\n\nformato extra:\nOtro fallo.',
      }),
    );

    renderRun();

    expect(
      await screen.findByText('Se conserva lo hecho en esta tarea.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/^La app puede arreglar/),
    ).not.toBeInTheDocument();
  });

  it('no lo dice cuando la ayuda viene de un error del agente', async () => {
    getRunMock.mockResolvedValueOnce(
      failedAttemptDetails({
        detail: 'El agente agotó el tiempo límite',
        lastFailure: 'formato:\nDiff in src/lib.rs',
      }),
    );

    renderRun();

    expect(
      await screen.findByText('El agente agotó el tiempo límite'),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Se conserva lo hecho en esta tarea.'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/^La app puede arreglar/),
    ).not.toBeInTheDocument();
  });

  it('no lo dice cuando la ayuda viene del límite de tokens', async () => {
    getRunMock.mockResolvedValueOnce(
      failedAttemptDetails({
        detail: 'formato:\nDiff in src/lib.rs',
        tokenLimit: true,
      }),
    );

    renderRun();

    expect(
      await screen.findByRole('heading', {
        name: 'La tarea 1 falló en el segundo intento',
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Se conserva lo hecho en esta tarea.'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/^La app puede arreglar/),
    ).not.toBeInTheDocument();
  });

  it('no propone arreglo cuando la comprobación ya lo tiene', async () => {
    getRunMock.mockResolvedValueOnce(
      failedAttemptDetails({
        checks: [
          {
            name: 'formato',
            command: 'cargo fmt --all --check',
            fix: 'cargo fmt --all',
          },
        ],
      }),
    );

    renderRun();

    expect(
      await screen.findByText('Se conserva lo hecho en esta tarea.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/^La app puede arreglar/),
    ).not.toBeInTheDocument();
  });
});

describe('RunView: correcciones de pull request', () => {
  const githubRemote = {
    name: 'origin',
    url: 'https://github.com/equipo/proyecto.git',
  };

  function correctionRun(overrides: Partial<Run> = {}): Run {
    return makeRun({
      id: 'r1',
      phase: { name: 'delivered' },
      project: makeConfig({ repo: '/tmp/proyecto', baseBranch: 'main' }),
      corrects: {
        runId: 'r0',
        remote: 'upstream',
        repo: 'equipo/proyecto',
        number: 12,
        url: 'https://github.com/equipo/proyecto/pull/12',
        branch: 'feature/x',
      },
      ...overrides,
    });
  }

  function githubRun(overrides: Partial<Run> = {}): Run {
    return makeRun({
      id: 'r1',
      phase: { name: 'delivered' },
      project: makeConfig({ repo: '/tmp/proyecto', baseBranch: 'main' }),
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://github.com/equipo/proyecto/tree/harness/r1',
          pullRequest:
            'https://github.com/equipo/proyecto/compare/main...harness/r1',
        },
      },
      pullRequest: {
        number: 7,
        url: 'https://github.com/equipo/proyecto/pull/7',
        state: 'open',
        draft: false,
        review: 'approved',
        checks: { passed: 1, pending: 0, failed: [] },
        repo: 'equipo/proyecto',
        checkedAt: '2026-12-24T10:10:00Z',
      },
      ...overrides,
    });
  }

  function commentsResult(overrides: Record<string, unknown> = {}) {
    return {
      number: 7,
      repo: 'equipo/proyecto',
      upToDate: true,
      truncated: false,
      open: true,
      comments: [
        {
          id: 'c1',
          kind: 'thread' as const,
          author: 'ana',
          body: 'Cambia esto',
          path: 'src/a.rs',
          line: 10,
          outdated: false,
          url: 'https://github.com/equipo/proyecto/pull/7#discussion_r1',
          at: '2026-12-24T10:00:00Z',
          replies: [],
        },
      ],
      ...overrides,
    };
  }

  it('en una corrección la cabecera dice qué pull request corrige en todas las fases', async () => {
    const phases: Run['phase'][] = [
      { name: 'preparing' },
      { name: 'drafting' },
      { name: 'implementing', task: 0, attempt: 1 },
      { name: 'delivered' },
    ];
    for (const phase of phases) {
      getRunMock.mockReset();
      getRunMock.mockResolvedValue(
        makeRunDetails({
          run: correctionRun({
            phase,
            request: 'Petición original',
            change: {
              id: 'cambio-1',
              title: 'Título del cambio',
              skipSpecs: false,
              openQuestions: [],
              tasks: [],
            },
          }),
          working: false,
        }),
      );
      const view = renderRun();
      expect(
        await screen.findByRole('heading', {
          level: 1,
          name: 'Título del cambio',
        }),
      ).toBeInTheDocument();
      expect(
        screen.getByText(/^Corrige la pull request #12 de equipo\/proyecto/),
      ).toBeInTheDocument();
      view.unmount();
    }
  });

  it('al empezar una corrección envía la petición exacta y abre la ejecución nueva', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    const result = commentsResult();
    pullRequestCommentsMock.mockResolvedValueOnce(result);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: githubRun(), working: false }),
    );
    const onRunStarted = vi.fn();
    const view = render(RunView, { runId: 'r1', onRunStarted });

    await user.click(
      await screen.findByRole('button', { name: 'Corregir' }),
    );
    const checkbox = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    await user.click(checkbox);
    await user.type(
      screen.getByLabelText('Algo más que añadir (opcional)'),
      'Nota',
    );
    const expected = correctionRequest(7, [], result.comments, 'Nota');
    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );

    await waitFor(() =>
      expect(startCorrectionMock).toHaveBeenCalledWith('r1', expected),
    );
    expect(onRunStarted).toHaveBeenCalledWith('r9');
    view.unmount();
  });

  it('si falla leer comentarios muestra Detalle de gh y deja reintentar', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: githubRun(), working: false }),
    );
    pullRequestCommentsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer los comentarios.\ngh: sin sesión',
    });

    renderRun();
    await user.click(
      await screen.findByRole('button', { name: 'Corregir' }),
    );
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se pudieron leer los comentarios.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('gh: sin sesión');
    expect(
      screen.getByRole('button', { name: 'Corregir' }),
    ).toBeInTheDocument();
  });

  it('si falla empezar conserva selección y nota y muestra Detalle de gh', async () => {
    const user = userEvent.setup();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: githubRun(), working: false }),
    );
    pullRequestCommentsMock.mockResolvedValue(commentsResult());
    startCorrectionMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se puede empezar.\ngh: rama desactualizada',
    });

    renderRun();
    await user.click(
      await screen.findByRole('button', { name: 'Corregir' }),
    );
    const checkbox = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    await user.click(checkbox);
    const note = screen.getByLabelText('Algo más que añadir (opcional)');
    await user.type(note, 'Nota conservada');
    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se puede empezar.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe(
      'gh: rama desactualizada',
    );
    expect(checkbox).toBeChecked();
    expect(note).toHaveValue('Nota conservada');
  });

  it('una respuesta tardía de comentarios de otra ejecución no cambia la visible', async () => {
    const user = userEvent.setup();
    const late = deferred<ReturnType<typeof commentsResult>>();
    pushTargetsMock.mockResolvedValue([githubRemote]);
    pullRequestCommentsMock.mockImplementation((id: string) => {
      if (id === 'r1') return late.promise;
      return Promise.resolve(commentsResult());
    });
    getRunMock.mockImplementation((id: string) => {
      if (id === 'r1') {
        return Promise.resolve(
          makeRunDetails({ run: githubRun(), working: false }),
        );
      }
      return Promise.resolve(
        makeRunDetails({ run: githubRun({ id: 'r2' }), working: false }),
      );
    });

    const view = render(RunView, { runId: 'r1' });
    const opener = await screen.findByRole('button', {
      name: 'Corregir',
    });
    await user.click(opener);
    expect(pullRequestCommentsMock).toHaveBeenCalledWith('r1');

    await view.rerender({ runId: 'r2' });
    expect(
      await screen.findByRole('button', { name: 'Corregir' }),
    ).toBeInTheDocument();

    late.resolve(commentsResult());
    await flushMicrotasks();
    expect(
      screen.queryByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).not.toBeInTheDocument();
  });

  it('subir una corrección a la pull request usa su remoto y separate falso sin pedir remotos', async () => {
    const user = userEvent.setup();
    const run = correctionRun();
    getRunMock.mockResolvedValue(makeRunDetails({ run, working: false }));

    renderRun();
    expect(
      await screen.findByText('¿Subo la corrección a la pull request #12?'),
    ).toBeInTheDocument();
    expect(pushTargetsMock).not.toHaveBeenCalled();
    expect(screen.queryByLabelText('Remoto')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Subir a la pull request' }),
    );
    await waitFor(() =>
      expect(pushRunMock).toHaveBeenCalledWith('r1', 'upstream', false),
    );
  });

  it('subir una corrección como rama aparte pasa separate verdadero', async () => {
    const user = userEvent.setup();
    const run = correctionRun();
    getRunMock.mockResolvedValue(makeRunDetails({ run, working: false }));

    renderRun();
    await screen.findByText('¿Subo la corrección a la pull request #12?');
    await user.click(
      screen.getByRole('button', { name: 'Subir como rama aparte' }),
    );
    await waitFor(() =>
      expect(pushRunMock).toHaveBeenCalledWith('r1', 'upstream', true),
    );
  });

  it('si falla subir a la pull request muestra el error y deja subir como rama aparte', async () => {
    const user = userEvent.setup();
    const run = correctionRun();
    pushRunMock
      .mockRejectedValueOnce({
        code: 'other',
        message: 'No se puede subir.\nfatal: pull request cerrada',
      })
      .mockResolvedValueOnce(undefined);
    getRunMock.mockResolvedValue(makeRunDetails({ run, working: false }));

    renderRun();
    await screen.findByText('¿Subo la corrección a la pull request #12?');
    await user.click(
      screen.getByRole('button', { name: 'Subir a la pull request' }),
    );
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No se puede subir.');
    expect(alert).toHaveTextContent('Detalle de git');
    expect(alert.querySelector('pre')?.textContent).toBe(
      'fatal: pull request cerrada',
    );
    const separate = screen.getByRole('button', {
      name: 'Subir como rama aparte',
    });
    await user.click(separate);
    await waitFor(() =>
      expect(pushRunMock).toHaveBeenLastCalledWith('r1', 'upstream', true),
    );
  });
});

describe('RunView: proyecto nuevo', () => {
  const origin = {
    name: 'origin',
    url: 'https://github.com/equipo/tienda.git',
  };

  function projectRun(overrides: Partial<Run> = {}): Run {
    return makeRun({
      id: 'r1',
      kind: 'project',
      phase: { name: 'delivered' },
      project: makeConfig({ repo: '/tmp/tienda', baseBranch: 'main' }),
      ...overrides,
    });
  }

  it('no enseña Al empezar ni el aviso de comprobaciones que faltan, y usa Proyecto nuevo', async () => {
    const run = projectRun({
      phase: { name: 'awaitingSpec' },
      change: makeChange(1),
      baseline: [
        {
          name: 'tests',
          passed: false,
          failedBefore: false,
          outputTail: 'fallo',
          durationMs: 1,
        },
      ],
      baselinePending: true,
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeSpecView({ run }));
    const view = renderRun({ projectName: 'Tienda' });

    await screen.findByRole('button', { name: 'Aprobar propuesta' });
    expect(screen.getByText(/Proyecto nuevo en Tienda/)).toBeInTheDocument();
    expect(
      screen.queryByRole('tab', { name: /Comprobaciones/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Al empezar' }),
    ).not.toBeInTheDocument();
    expect(
      view.container.querySelector('[data-notice="baseline"]'),
    ).toBeNull();
  });

  it('no avisa de resultado sin verificar en un proyecto nuevo', async () => {
    const run = projectRun({
      phase: { name: 'awaitingResult' },
      change: makeChange(1),
      result: makeResultSummary({ checks: [] }),
      diffReviews: [],
    });
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({ run, working: false }),
    );
    approvalViewMock.mockResolvedValueOnce(makeResultView({ run }));
    renderRun();

    await screen.findByRole('button', { name: 'Crear la rama' });
    expect(
      screen.queryByText('Este resultado no se ha verificado'),
    ).not.toBeInTheDocument();
  });

  it('no ofrece crear repositorio hasta leer los remotos', async () => {
    const pending = deferred<{ name: string; url: string }[]>();
    pushTargetsMock.mockReset();
    pushTargetsMock.mockReturnValueOnce(pending.promise);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: projectRun(), working: false }),
    );
    renderRun();

    await waitFor(() => expect(pushTargetsMock).toHaveBeenCalledTimes(1));
    expect(
      screen.queryByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).not.toBeInTheDocument();

    pending.resolve([]);
    expect(
      await screen.findByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).toBeInTheDocument();
  });

  it('crea el repositorio, vuelve a leer los remotos y sigue con Crear pull request', async () => {
    const user = userEvent.setup();
    const pushed = {
      remote: 'origin',
      commit: 'abc123',
      at: '2026-12-24T10:00:00Z',
      links: {
        branch: 'https://github.com/equipo/tienda/tree/harness/r1',
        pullRequest:
          'https://github.com/equipo/tienda/compare/main...harness/r1',
      },
    };
    pushTargetsMock
      .mockResolvedValueOnce([])
      .mockResolvedValue([origin]);
    getRunMock
      .mockResolvedValueOnce(
        makeRunDetails({ run: projectRun(), working: false }),
      )
      .mockResolvedValue(
        makeRunDetails({ run: projectRun({ pushed }), working: false }),
      );
    renderRun();

    await user.click(
      await screen.findByRole('button', { name: 'Crear repositorio en GitHub' }),
    );
    const name = await screen.findByLabelText('Nombre');
    expect(name).toHaveValue('tienda');
    await user.click(screen.getByRole('button', { name: 'Crear y subir' }));

    await waitFor(() =>
      expect(createRepositoryMock).toHaveBeenCalledWith('r1', 'tienda'),
    );
    await waitFor(() => expect(pushTargetsMock).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByRole('button', { name: 'Crear pull request' }),
    ).toBeInTheDocument();
  });

  it('si la subida falla tras crear el repositorio relee los remotos y deja Subir rama', async () => {
    const user = userEvent.setup();
    pushTargetsMock
      .mockResolvedValueOnce([])
      .mockResolvedValue([origin]);
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: projectRun(), working: false }),
    );
    createRepositoryMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo subir la rama.\nfatal: rechazado',
    });
    renderRun();

    await user.click(
      await screen.findByRole('button', { name: 'Crear repositorio en GitHub' }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Crear y subir' }),
    );

    await waitFor(() =>
      expect(createRepositoryMock).toHaveBeenCalledWith('r1', 'tienda'),
    );
    await waitFor(() => expect(pushTargetsMock).toHaveBeenCalledTimes(2));
    expect(
      await screen.findByRole('button', { name: 'Subir rama' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent(
      'No se pudo subir la rama.',
    );
    expect(screen.queryByLabelText('Nombre')).not.toBeInTheDocument();
  });
});
