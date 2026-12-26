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
  getRequestBranchDraft,
  getRequestDraft,
  getRequestKindDraft,
  setProjectDraft,
  setRequestBranchDraft,
  setRequestDepthDraft,
  setRequestDraft,
  setRequestKindDraft,
} from './drafts';
import { formFromProject } from './config';
import { makeConfig, makeProject, makeRunSummary } from '../test/fixtures';
import type {
  ActiveSkill,
  ImportedWorkItem,
  Project,
  ProjectAgent,
  RunSummary,
  WorkItem,
  WorkItemSummary,
  WorkItemsStatus,
} from './api';

const {
  startRunMock,
  projectBranchesMock,
  listProjectsMock,
  workItemsStatusMock,
  connectWorkItemsMock,
  disconnectWorkItemsMock,
  searchWorkItemsMock,
  getWorkItemMock,
} = vi.hoisted(() => ({
  startRunMock: vi.fn(),
  projectBranchesMock: vi.fn(),
  listProjectsMock: vi.fn(),
  workItemsStatusMock: vi.fn(),
  connectWorkItemsMock: vi.fn(),
  disconnectWorkItemsMock: vi.fn(),
  searchWorkItemsMock: vi.fn(),
  getWorkItemMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    startRun: startRunMock,
    projectBranches: projectBranchesMock,
    listProjects: listProjectsMock,
    workItemsStatus: workItemsStatusMock,
    connectWorkItems: connectWorkItemsMock,
    disconnectWorkItems: disconnectWorkItemsMock,
    searchWorkItems: searchWorkItemsMock,
    getWorkItem: getWorkItemMock,
  };
});

import ProjectView from './ProjectView.svelte';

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

beforeEach(() => {
  localStorage.clear();
  startRunMock.mockReset();
  projectBranchesMock.mockReset();
  projectBranchesMock.mockResolvedValue({ branches: [] });
  listProjectsMock.mockReset();
  workItemsStatusMock.mockReset();
  connectWorkItemsMock.mockReset();
  disconnectWorkItemsMock.mockReset();
  searchWorkItemsMock.mockReset();
  getWorkItemMock.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
});

function renderView(
  options: {
    project?: Project;
    runs?: RunSummary[];
    runsLoading?: boolean;
    runsError?: string | null;
    warnings?: string[];
    onOpenRun?: (id: string) => void;
    onRunStarted?: (id: string) => void;
    onOpenSettings?: () => void;
    onOpenAgents?: () => void;
    onProjectUpdated?: (project: Project) => void;
  } = {},
) {
  const project = options.project ?? makeProject();
  const onOpenRun = options.onOpenRun ?? vi.fn();
  const onRunStarted = options.onRunStarted;
  const onOpenSettings = options.onOpenSettings ?? vi.fn();
  const onOpenAgents = options.onOpenAgents ?? vi.fn();
  const onProjectUpdated = options.onProjectUpdated;
  const props = {
    project,
    runs: options.runs ?? [],
    runsLoading: options.runsLoading ?? false,
    runsError: options.runsError ?? null,
    warnings: options.warnings ?? [],
    onOpenRun,
    onRunStarted,
    onOpenSettings,
    onOpenAgents,
    onProjectUpdated,
  };
  const view = render(ProjectView, props);
  return {
    ...view,
    project,
    onOpenRun,
    onOpenSettings,
    onOpenAgents,
    onProjectUpdated,
    props,
  };
}

describe('ProjectView', () => {
  it('muestra la cabecera con ruta, rama y número de comprobaciones', async () => {
    const project = makeProject({
      name: 'Tienda',
      config: makeConfig({
        repo: '/tmp/tienda',
        baseBranch: 'main',
        checks: [
          { name: 'tests', command: 'npm test' },
          { name: 'lint', command: 'npm run lint' },
        ],
      }),
    });
    const onOpenSettings = vi.fn();
    renderView({ project, onOpenSettings });

    expect(
      screen.getByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByText('/tmp/tienda')).toBeInTheDocument();
    expect(
      screen.getByText('Rama habitual: main. 2 comprobaciones'),
    ).toBeInTheDocument();

    await userEvent
      .setup()
      .click(screen.getByRole('button', { name: 'Configuración' }));
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it('agrupa las ejecuciones, oculta los grupos vacíos y respeta el orden recibido', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    const now = new Date().toISOString();
    const finishedNew = makeRunSummary({
      id: 'f2',
      projectId: 'p1',
      request: 'Entregada nueva',
      phase: { name: 'delivered' },
      createdAt: now,
    });
    const working = makeRunSummary({
      id: 'w1',
      projectId: 'p1',
      request: 'Implementando',
      phase: { name: 'implementing', task: 1, attempt: 1 },
      working: true,
      taskCount: 3,
      createdAt: now,
    });
    const waitingBug = makeRunSummary({
      id: 'b1',
      projectId: 'p1',
      request: 'Bug en el carrito',
      kind: 'bug',
      phase: { name: 'awaitingSpec' },
      working: false,
      createdAt: now,
    });
    const finishedOld = makeRunSummary({
      id: 'f1',
      projectId: 'p1',
      request: 'Entregada antigua',
      phase: { name: 'delivered' },
      createdAt: now,
    });
    const runs = [finishedNew, working, waitingBug, finishedOld];
    const { onOpenRun } = renderView({
      project,
      runs,
      warnings: ['se omite la ejecución rota'],
    });

    expect(screen.getByText('se omite la ejecución rota')).toBeInTheDocument();

    const groupTitles = screen
      .getAllByRole('heading', { level: 3 })
      .map((heading) => heading.textContent?.trim());
    expect(groupTitles).toEqual(['Te esperan', 'En marcha', 'Terminadas']);

    expect(screen.getByText('Revisa la propuesta')).toBeInTheDocument();
    expect(screen.getByText('Implementa la tarea 2 de 3')).toBeInTheDocument();
    expect(screen.getAllByText('Entregada')[0]).toHaveClass('run-line');
    expect(screen.getByText(/Bug, pedido/)).toBeInTheDocument();
    expect(screen.getAllByText(/Cambio, pedido/).length).toBeGreaterThan(0);

    const waitingGroup = screen
      .getByRole('heading', { name: 'Te esperan' })
      .closest('.run-group') as HTMLElement;
    expect(within(waitingGroup).getAllByRole('button')).toHaveLength(2);
    const waitingRow = waitingGroup.querySelector('.run-row');
    expect(waitingRow?.querySelector('.run-dot')).toHaveAttribute(
      'data-state',
      'waiting',
    );
    const workingRow = screen
      .getByText('Implementando')
      .closest('.run-row');
    expect(workingRow?.querySelector('.run-dot')).toHaveAttribute(
      'data-state',
      'working',
    );

    const finishedGroup = screen
      .getByRole('heading', { name: 'Terminadas' })
      .closest('.run-group') as HTMLElement;
    const finishedTitles = within(finishedGroup)
      .getAllByRole('button')
      .map((button) => button.querySelector('.run-title')?.textContent?.trim());
    expect(finishedTitles).toEqual(['Entregada nueva', 'Entregada antigua']);

    await user.click(
      screen.getByRole('button', { name: /Bug en el carrito/ }),
    );
    expect(onOpenRun).toHaveBeenCalledWith('b1');

    await user.click(within(waitingGroup).getByRole('button', { name: 'Revisar' }));
    expect(onOpenRun).toHaveBeenCalledTimes(2);
    expect(onOpenRun).toHaveBeenLastCalledWith('b1');
  });

  it('muestra el botón Revisar solo en las ejecuciones que esperan al usuario', async () => {
    const project = makeProject({ id: 'p1' });
    const now = new Date().toISOString();
    renderView({
      project,
      runs: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Espera',
          phase: { name: 'awaitingResult' },
          createdAt: now,
        }),
        makeRunSummary({
          id: 'r2',
          projectId: 'p1',
          request: 'Trabaja',
          phase: { name: 'drafting' },
          working: true,
          createdAt: now,
        }),
      ],
    });

    expect(screen.getAllByRole('button', { name: 'Revisar' })).toHaveLength(1);
  });

  it('sin ejecuciones muestra el mensaje vacío', () => {
    renderView();
    expect(
      screen.getByText('Aquí verás lo que pidas.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('heading', { level: 3 })).not.toBeInTheDocument();
  });

  it('muestra el error si no se pueden leer las ejecuciones', () => {
    renderView({ runsError: 'No se pudieron leer las ejecuciones.' });

    expect(screen.getByRole('alert')).toHaveTextContent(
      'No se pudieron leer las ejecuciones.',
    );
    expect(
      screen.getByText('Aquí verás lo que pidas.'),
    ).toBeInTheDocument();
  });

  it('sustituye la petición por el título cuando la propuesta ya está redactada', () => {
    const project = makeProject({ id: 'p1' });
    renderView({
      project,
      runs: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Petición original',
          title: 'Título de la propuesta',
          createdAt: new Date().toISOString(),
        }),
      ],
    });

    expect(screen.getByText('Título de la propuesta')).toBeInTheDocument();
    expect(screen.queryByText('Petición original')).not.toBeInTheDocument();
  });

  it('las terminadas se muestran de diez en diez con Ver más', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    const runs = Array.from({ length: 12 }, (_, index) =>
      makeRunSummary({
        id: `r${index}`,
        projectId: 'p1',
        request: `Ejecución ${index}`,
        phase: { name: 'delivered' },
        createdAt: new Date().toISOString(),
      }),
    );
    renderView({ project, runs });

    const runButtons = () =>
      Array.from(document.querySelectorAll<HTMLElement>('.run-open'));

    expect(runButtons()).toHaveLength(10);
    expect(runButtons()[0]).toHaveTextContent('Ejecución 0');
    expect(runButtons()[9]).toHaveTextContent('Ejecución 9');

    await user.click(screen.getByRole('button', { name: 'Ver más' }));
    expect(runButtons()).toHaveLength(12);
    expect(runButtons()[11]).toHaveTextContent('Ejecución 11');
    expect(
      screen.queryByRole('button', { name: 'Ver más' }),
    ).not.toBeInTheDocument();
  });

  it('no envía una petición vacía o con espacios', async () => {
    const user = userEvent.setup();
    renderView();

    const button = screen.getByRole('button', { name: 'Empezar' });
    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    expect(button).toBeDisabled();

    await user.type(textarea, '   ');
    expect(button).toBeDisabled();
    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });
    expect(startRunMock).not.toHaveBeenCalled();
  });

  it('envía la petición con Cmd+Intro, borra el borrador y abre la ejecución', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r1');
    const { onOpenRun } = renderView({ project });

    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    expect(textarea).toHaveAttribute(
      'placeholder',
      'Describe el cambio que quieres.',
    );
    await user.type(textarea, 'Añade envío gratis');
    expect(getRequestDraft(project.id)).toBe('Añade envío gratis');

    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Añade envío gratis',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
    expect(getRequestDraft(project.id)).toBe('');
    expect(textarea).toHaveValue('');
  });

  it('usa onRunStarted al iniciar una ejecución si está disponible', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r9');
    const onOpenRun = vi.fn();
    const onRunStarted = vi.fn();
    renderView({ project, onOpenRun, onRunStarted });

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Nuevo cambio',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() => expect(onRunStarted).toHaveBeenCalledWith('r9'));
    expect(onOpenRun).not.toHaveBeenCalled();
  });

  it('si falla el envío, muestra el motivo y conserva el texto y el borrador', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Ya hay una ejecución en marcha en este proyecto.',
    });
    const { onOpenRun } = renderView({ project });

    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    await user.type(textarea, 'Cambio importante');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Ya hay una ejecución en marcha en este proyecto.',
    );
    expect(textarea).toHaveValue('Cambio importante');
    expect(getRequestDraft(project.id)).toBe('Cambio importante');
    expect(onOpenRun).not.toHaveBeenCalled();
  });

  it('evita el doble envío mientras la petición está en curso', async () => {
    const user = userEvent.setup();
    const pending = deferred<string>();
    startRunMock.mockReturnValueOnce(pending.promise);
    const { onOpenRun } = renderView();

    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    await user.type(textarea, 'Cambio');
    const button = screen.getByRole('button', { name: 'Empezar' });
    await user.click(button);

    expect(startRunMock).toHaveBeenCalledTimes(1);
    expect(button).toBeDisabled();
    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });
    await fireEvent.click(button);
    expect(startRunMock).toHaveBeenCalledTimes(1);

    pending.resolve('r1');
    await waitFor(() => expect(onOpenRun).toHaveBeenCalledWith('r1'));
  });

  it('permite elegir Bug, cambia etiqueta y marcador, y envía el tipo', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r1');
    const { onOpenRun } = renderView({ project });

    const changeRadio = screen.getByRole('radio', { name: 'Cambio' });
    const bugRadio = screen.getByRole('radio', { name: 'Bug' });
    expect(changeRadio).toBeChecked();
    expect(bugRadio).not.toBeChecked();
    const changeField = screen.getByLabelText('¿Qué quieres cambiar?');
    expect(changeField).toBeInTheDocument();
    expect(changeField).toHaveAttribute(
      'placeholder',
      'Describe el cambio que quieres.',
    );

    await user.click(bugRadio);
    expect(bugRadio).toBeChecked();
    const bugField = screen.getByLabelText('¿Qué falla?');
    expect(bugField).toHaveAttribute(
      'placeholder',
      'Cuenta qué falla: qué esperabas, qué ocurre y cómo provocarlo.',
    );
    expect(getRequestKindDraft(project.id)).toBe('bug');

    await user.type(bugField, 'El envío falla');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'El envío falla',
        'bug',
        'quick',
        null,
        null,
        null,
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
    expect(getRequestDraft(project.id)).toBe('');
    expect(getRequestKindDraft(project.id)).toBe('change');
    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue('');
  });

  it('conserva texto y tipo al fallar el envío', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Ya hay una ejecución en marcha en este proyecto.',
    });
    renderView({ project });

    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    const textarea = screen.getByLabelText('¿Qué falla?');
    await user.type(textarea, 'El envío falla');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Ya hay una ejecución en marcha en este proyecto.',
    );
    expect(textarea).toHaveValue('El envío falla');
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
    expect(getRequestDraft(project.id)).toBe('El envío falla');
    expect(getRequestKindDraft(project.id)).toBe('bug');
  });

  it('conserva texto y tipo al cambiar de proyecto y volver', async () => {
    const user = userEvent.setup();
    const first = makeProject({ id: 'p1', name: 'Uno' });
    const second = makeProject({ id: 'p2', name: 'Dos' });
    const view = renderView({ project: first });

    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    await user.type(screen.getByLabelText('¿Qué falla?'), 'Fallo del primero');

    await view.rerender({ ...view.props, project: second });
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue('');
    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();

    await view.rerender({ ...view.props, project: first });
    expect(screen.getByLabelText('¿Qué falla?')).toHaveValue(
      'Fallo del primero',
    );
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
  });

  it('lee un borrador antiguo que solo guarda texto como Cambio', () => {
    const project = makeProject();
    setRequestDraft(project.id, 'Borrador antiguo');
    renderView({ project });

    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue(
      'Borrador antiguo',
    );
    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();
    expect(getRequestKindDraft(project.id)).toBe('change');
  });

  it('no toca el borrador ni el tipo de otro proyecto si se cambia durante el envío', async () => {
    const user = userEvent.setup();
    const pending = deferred<string>();
    startRunMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({ id: 'p1' });
    const second = makeProject({ id: 'p2' });
    setRequestDraft('p2', 'Texto del segundo');
    setRequestKindDraft('p2', 'bug');
    const { onOpenRun, rerender, props } = renderView({ project: first });

    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    await user.type(screen.getByLabelText('¿Qué falla?'), 'Fallo del primero');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await rerender({ ...props, project: second });
    pending.resolve('r1');
    await flushMicrotasks();

    expect(getRequestDraft('p1')).toBe('');
    expect(getRequestKindDraft('p1')).toBe('change');
    expect(getRequestDraft('p2')).toBe('Texto del segundo');
    expect(getRequestKindDraft('p2')).toBe('bug');
    expect(screen.getByLabelText('¿Qué falla?')).toHaveValue(
      'Texto del segundo',
    );
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
    expect(onOpenRun).not.toHaveBeenCalled();
  });

  it('una respuesta tardía fallida de otro proyecto no muestra el error en el actual', async () => {
    const user = userEvent.setup();
    const pending = deferred<string>();
    startRunMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({ id: 'p1' });
    const second = makeProject({ id: 'p2' });
    const view = renderView({ project: first });

    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Cambio');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await view.rerender({ ...view.props, project: second });
    pending.reject({ code: 'busy', message: 'Error del proyecto uno' });
    await flushMicrotasks();

    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue('');
  });

  it('recupera el borrador al volver a montar la vista', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    const first = renderView({ project });

    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    await user.type(textarea, 'Texto a medias');
    first.unmount();

    renderView({ project });
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue(
      'Texto a medias',
    );
  });

  it('avisa junto a Empezar de que no hay comprobaciones guardadas sin impedir enviar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ config: makeConfig({ checks: [] }) });
    startRunMock.mockResolvedValueOnce('r1');
    const onOpenSettings = vi.fn();
    const { onOpenRun } = renderView({ project, onOpenSettings });

    expect(
      screen.getByText(
        'Este proyecto no tiene comprobaciones: el cambio no se verificará.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Abrir configuración' }));
    expect(onOpenSettings).toHaveBeenCalledTimes(1);

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Añade envío gratis',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Añade envío gratis',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
  });

  it('avisa de configuración sin guardar si hay borrador y ofrece abrirla', async () => {
    const user = userEvent.setup();
    const project = makeProject({ config: makeConfig({ checks: [] }) });
    const draft = formFromProject(project);
    draft.name = 'Nombre sin guardar';
    setProjectDraft(project.id, 'config', JSON.stringify(draft));
    const onOpenSettings = vi.fn();
    renderView({ project, onOpenSettings });

    expect(
      screen.getByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Este proyecto no tiene comprobaciones: el cambio no se verificará.',
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Abrir configuración' }));
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it('muestra nombres y rutas largas sin espacios completos', () => {
    const longName = 'proyecto' + 'x'.repeat(120);
    const longPath = '/tmp/' + 'y'.repeat(160);
    const project = makeProject({
      id: 'p1',
      name: longName,
      config: makeConfig({ repo: longPath }),
    });
    renderView({
      project,
      runs: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'peticion' + 'z'.repeat(140),
          createdAt: new Date().toISOString(),
        }),
      ],
    });

    expect(screen.getByRole('heading', { name: longName })).toBeInTheDocument();
    expect(screen.getByText(longPath)).toHaveClass('repo-path');
    expect(screen.getByText('peticion' + 'z'.repeat(140))).toBeInTheDocument();
  });
});

describe('ProjectView: tamaño de la revisión', () => {
  it('empieza en Rápida, explica cada una, la recuerda y envía la completa', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r1');
    const first = renderView({ project });

    expect(screen.getByRole('group', { name: 'Revisión' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'Rápida' })).toBeChecked();
    expect(screen.getByText('Una propuesta y dos revisores.')).toBeInTheDocument();
    await user.click(screen.getByRole('radio', { name: 'Completa' }));
    expect(
      screen.getByText(
        'Primero decides el alcance; después, cuatro revisores. Para cambios grandes.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    renderView({ project });
    expect(screen.getByRole('radio', { name: 'Completa' })).toBeChecked();
    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Grande');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    expect(startRunMock).toHaveBeenCalledWith(
      project.id,
      'Grande',
      'change',
      'full',
      null,
      null,
      null,
    );
  });

  it('con Bug no se ofrece y se envía rápida', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    await user.click(screen.getByRole('radio', { name: 'Completa' }));
    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    expect(screen.queryByRole('radio', { name: 'Completa' })).toBeNull();
    await user.type(screen.getByLabelText('¿Qué falla?'), 'Falla');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    expect(startRunMock).toHaveBeenCalledWith(
      project.id,
      'Falla',
      'bug',
      'quick',
      null,
      null,
      null,
    );
  });
});

describe('ProjectView: rama de partida', () => {
  it('lista la del proyecto primero sin repetir, guarda la elegida y la envía', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    projectBranchesMock.mockResolvedValueOnce({
      branches: ['dev', 'main', 'dev', 'feature/x'],
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    await waitFor(() =>
      expect(
        Array.from(select.options).map((option) => option.value),
      ).toEqual(['main', 'dev', 'feature/x']),
    );
    expect(select).toHaveValue('main');

    await user.selectOptions(select, 'feature/x');
    expect(getRequestBranchDraft(project.id)).toBe('feature/x');
    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Desde otra rama',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Desde otra rama',
        'change',
        'quick',
        'feature/x',
        null,
        null,
      ),
    );
    expect(getRequestBranchDraft(project.id)).toBe('');
    await waitFor(() => expect(select).toHaveValue('main'));
  });

  it('sin elegir otra, sigue a la de la configuración aunque cambie', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    projectBranchesMock.mockResolvedValue({ branches: ['main', 'dev'] });
    startRunMock.mockResolvedValueOnce('r1');
    const { rerender, props } = renderView({ project });
    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    await waitFor(() => expect(select.options).toHaveLength(2));

    await user.selectOptions(select, 'dev');
    await user.selectOptions(select, 'main');
    expect(getRequestBranchDraft(project.id)).toBe('');

    await rerender({
      ...props,
      project: makeProject({
        id: 'p1',
        config: makeConfig({ baseBranch: 'dev' }),
      }),
    });
    await waitFor(() => expect(select).toHaveValue('dev'));
    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Algo');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Algo',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
  });

  it('avisa si la petición nombra otra rama y deja cambiar a ella', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    projectBranchesMock.mockResolvedValueOnce({
      branches: ['main', 'feature/x'],
    });
    renderView({ project });
    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    await waitFor(() => expect(select.options).toHaveLength(2));

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Usa la rama feature/x',
    );
    expect(
      screen
        .getByRole('button', { name: 'Partir de la que nombras' })
        .closest('[role="status"]'),
    ).toHaveTextContent(
      'Tu petición nombra la rama feature/x, pero partirá de main.',
    );
    await user.click(
      screen.getByRole('button', { name: 'Partir de la que nombras' }),
    );
    expect(select).toHaveValue('feature/x');
    expect(
      screen.queryByRole('button', { name: 'Partir de la que nombras' }),
    ).not.toBeInTheDocument();
  });

  it('vuelve a la del proyecto si la rama guardada ya no existe', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    setRequestBranchDraft(project.id, 'borrada');
    projectBranchesMock.mockResolvedValueOnce({ branches: ['main', 'dev'] });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    await waitFor(() =>
      expect(Array.from(select.options).map((o) => o.value)).toEqual([
        'main',
        'dev',
      ]),
    );
    expect(select).toHaveValue('main');

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Con la del proyecto',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Con la del proyecto',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
  });

  it('mientras carga ofrece solo la del proyecto y deja enviar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    setRequestBranchDraft(project.id, 'dev');
    const pending = deferred<{ branches: string[] }>();
    projectBranchesMock.mockReturnValueOnce(pending.promise);
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    expect(Array.from(select.options).map((o) => o.value)).toEqual(['main']);
    expect(select).toHaveValue('main');

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Mientras carga',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Mientras carga',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
    pending.resolve({ branches: ['main', 'dev'] });
    await flushMicrotasks();
    expect(getRequestBranchDraft(project.id)).toBe('');
  });

  it('si falla la carga ofrece solo la del proyecto y deja enviar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    setRequestBranchDraft(project.id, 'dev');
    projectBranchesMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer las ramas.',
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });
    await flushMicrotasks();

    const select = screen.getByLabelText('Partir de') as HTMLSelectElement;
    expect(Array.from(select.options).map((o) => o.value)).toEqual(['main']);
    expect(select).toHaveValue('main');

    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Sin ramas');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Sin ramas',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );
  });

  it('una respuesta atrasada de las ramas de otro proyecto no cambia la lista', async () => {
    const first = makeProject({ id: 'p1' });
    const second = makeProject({ id: 'p2' });
    const pending = deferred<{ branches: string[] }>();
    projectBranchesMock.mockImplementation((id: string) =>
      id === 'p1'
        ? pending.promise
        : Promise.resolve({ branches: ['main', 'dos'] }),
    );
    const view = renderView({ project: first });
    await view.rerender({ ...view.props, project: second });

    await waitFor(() =>
      expect(
        Array.from(
          (screen.getByLabelText('Partir de') as HTMLSelectElement).options,
        ).map((option) => option.value),
      ).toEqual(['main', 'dos']),
    );

    pending.resolve({ branches: ['main', 'uno'] });
    await flushMicrotasks();
    expect(
      Array.from(
        (screen.getByLabelText('Partir de') as HTMLSelectElement).options,
      ).map((option) => option.value),
    ).toEqual(['main', 'dos']);
    expect(screen.getByLabelText('Partir de')).toHaveValue('main');
  });

  it('recuerda la rama elegida por proyecto', async () => {
    const first = makeProject({ id: 'p1' });
    const second = makeProject({ id: 'p2' });
    setRequestBranchDraft('p1', 'uno');
    setRequestBranchDraft('p2', 'dos');
    projectBranchesMock.mockImplementation((id: string) =>
      Promise.resolve({
        branches: id === 'p1' ? ['main', 'uno'] : ['main', 'dos'],
      }),
    );
    const view = renderView({ project: first });

    await waitFor(() =>
      expect(screen.getByLabelText('Partir de')).toHaveValue('uno'),
    );
    await view.rerender({ ...view.props, project: second });
    await waitFor(() =>
      expect(screen.getByLabelText('Partir de')).toHaveValue('dos'),
    );
    await view.rerender({ ...view.props, project: first });
    await waitFor(() =>
      expect(screen.getByLabelText('Partir de')).toHaveValue('uno'),
    );
  });
});

function activeSkill(
  id: string,
  name: string,
  roles: ActiveSkill['roles'] = ['implementer'],
): ActiveSkill {
  return {
    id,
    name,
    description: 'Descripción',
    origin: { kind: 'claude', label: 'Claude' },
    hash: `hash-${id}`,
    roles,
    includeDocuments: false,
    instructionsChars: 400,
    documentsChars: 0,
  };
}

describe('ProjectView: skills de la petición', () => {
  it('sin skills activas no muestra el bloque', () => {
    renderView({ project: makeProject() });
    expect(
      screen.queryByRole('group', { name: 'Skills' }),
    ).not.toBeInTheDocument();
  });

  it('muestra una casilla marcada por skill y no cambia el proyecto al quitar una', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      skills: [
        activeSkill('claude:diseno', 'Diseño'),
        activeSkill('own:mia', 'Mía', ['drafter']),
      ],
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const block = screen.getByRole('group', { name: 'Skills' });
    const diseno = within(block).getByRole('checkbox', { name: 'Diseño' });
    const mia = within(block).getByRole('checkbox', { name: 'Mía' });
    expect(diseno).toBeChecked();
    expect(mia).toBeChecked();

    await user.click(diseno);
    expect(diseno).not.toBeChecked();
    expect(mia).toBeChecked();

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Añade envío gratis',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Añade envío gratis',
        'change',
        'quick',
        null,
        ['own:mia'],
        null,
      ),
    );
    await waitFor(() => expect(diseno).toBeChecked());
    expect(project.skills?.map((skill) => skill.id)).toEqual([
      'claude:diseno',
      'own:mia',
    ]);
  });

  it('si todas siguen marcadas envía null y con un bug también ofrece el bloque', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      skills: [activeSkill('claude:diseno', 'Diseño')],
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    const block = screen.getByRole('group', { name: 'Skills' });
    expect(
      within(block).getByRole('checkbox', { name: 'Diseño' }),
    ).toBeChecked();
    await user.type(screen.getByLabelText('¿Qué falla?'), 'El envío falla');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'El envío falla',
        'bug',
        'quick',
        null,
        null,
        null,
      ),
    );
  });

  it('si se quitan todas envía una lista vacía', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      skills: [activeSkill('claude:diseno', 'Diseño')],
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const block = screen.getByRole('group', { name: 'Skills' });
    await user.click(within(block).getByRole('checkbox', { name: 'Diseño' }));
    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Sin skills',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Sin skills',
        'change',
        'quick',
        null,
        [],
        null,
      ),
    );
  });
});

function projectAgent(
  id: string,
  name: string,
  kind: 'implementer' | 'reviewer' = 'reviewer',
): ProjectAgent {
  return {
    id,
    name,
    instructions: 'Instrucciones',
    kind,
    paths: kind === 'implementer' ? ['ui/'] : [],
    stages: kind === 'reviewer' ? ['diff'] : [],
    choice: null,
    skills: [],
  };
}

describe('ProjectView: agentes de la petición', () => {
  it('sin agentes no muestra el bloque y el botón Agentes abre el callback', async () => {
    const user = userEvent.setup();
    const onOpenAgents = vi.fn();
    renderView({ project: makeProject(), onOpenAgents });
    expect(
      screen.queryByRole('group', { name: 'Agentes' }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Agentes' }));
    expect(onOpenAgents).toHaveBeenCalledTimes(1);
  });

  it('deja fuera un agente solo en esa petición y al empezar vuelve a estar marcado', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      agents: [
        projectAgent('g1', 'Seguridad'),
        projectAgent('g2', 'UI', 'implementer'),
      ],
    });
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    const block = screen.getByRole('group', { name: 'Agentes' });
    const seguridad = within(block).getByRole('checkbox', {
      name: 'Seguridad',
    });
    const ui = within(block).getByRole('checkbox', { name: 'UI' });
    expect(seguridad).toBeChecked();
    expect(ui).toBeChecked();

    await user.click(ui);
    expect(ui).not.toBeChecked();
    expect(seguridad).toBeChecked();

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Añade envío gratis',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Añade envío gratis',
        'change',
        'quick',
        null,
        null,
        ['g1'],
      ),
    );
    await waitFor(() => expect(ui).toBeChecked());
    expect(project.agents?.map((agent) => agent.id)).toEqual(['g1', 'g2']);
  });

  it('si todas siguen marcadas envía null y si se quitan todas envía una lista vacía', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      agents: [projectAgent('g1', 'Seguridad')],
    });
    startRunMock.mockResolvedValueOnce('r1').mockResolvedValueOnce('r2');
    renderView({ project });

    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Primera',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenNthCalledWith(
        1,
        'p1',
        'Primera',
        'change',
        'quick',
        null,
        null,
        null,
      ),
    );

    const block = screen.getByRole('group', { name: 'Agentes' });
    await user.click(
      within(block).getByRole('checkbox', { name: 'Seguridad' }),
    );
    await user.type(
      screen.getByLabelText('¿Qué quieres cambiar?'),
      'Segunda',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await waitFor(() =>
      expect(startRunMock).toHaveBeenNthCalledWith(
        2,
        'p1',
        'Segunda',
        'change',
        'quick',
        null,
        null,
        [],
      ),
    );
  });
});

function azureConnected(): WorkItemsStatus {
  return {
    configured: {
      label: 'org/proyecto',
      webUrl: 'https://dev.azure.com/org/proyecto',
      email: null,
    },
    hasToken: true,
    suggestedUrl: null,
  };
}

function jiraConnected(): WorkItemsStatus {
  return {
    configured: {
      label: 'equipo/PROJ',
      webUrl: 'https://equipo.atlassian.net/browse/PROJ',
      email: 'ana@example.com',
    },
    hasToken: true,
    suggestedUrl: null,
  };
}

function azureSummary(
  overrides: Partial<WorkItemSummary> = {},
): WorkItemSummary {
  return {
    id: 42,
    key: '#42',
    title: 'El envío falla',
    itemType: 'Bug',
    state: 'Active',
    assignedTo: 'Ana',
    suggestedKind: 'bug',
    webUrl: 'https://dev.azure.com/org/proyecto/_workitems/edit/42',
    ...overrides,
  };
}

function jiraSummary(
  overrides: Partial<WorkItemSummary> = {},
): WorkItemSummary {
  return azureSummary({
    key: 'PROJ-12',
    webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
    ...overrides,
  });
}

function azureBug(overrides: Partial<WorkItem> = {}): WorkItem {
  return {
    provider: 'azuredevops',
    id: 42,
    key: '#42',
    title: 'El envío falla',
    itemType: 'Bug',
    state: 'Active',
    assignedTo: 'Ana',
    suggestedKind: 'bug',
    description: 'Falla al pagar.',
    reproSteps: '1. Abre el carrito\n2. Pulsa pagar',
    acceptanceCriteria: 'Debe pagar.',
    tags: ['envío'],
    webUrl: 'https://dev.azure.com/org/proyecto/_workitems/edit/42',
    links: [{ label: 'Foro', url: 'https://example.com/hilo' }],
    attachments: [
      { name: 'captura.png', sizeBytes: 1024 },
      { name: 'consola.txt', sizeBytes: null },
    ],
    ...overrides,
  };
}

function jiraBug(overrides: Partial<WorkItem> = {}): WorkItem {
  return azureBug({
    provider: 'jira',
    key: 'PROJ-12',
    webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
    ...overrides,
  });
}

function azureImported(
  overrides: Partial<WorkItem> = {},
): ImportedWorkItem {
  const item = azureBug(overrides);
  return {
    item,
    requestText: `${item.key} (${item.itemType}): ${item.title}\n\n${item.description}`,
  };
}

function jiraImported(
  overrides: Partial<WorkItem> = {},
): ImportedWorkItem {
  const item = jiraBug(overrides);
  return {
    item,
    requestText: `${item.key} (${item.itemType}): ${item.title}\n\n${item.description}`,
  };
}

describe('ProjectView: Azure DevOps', () => {
  it('abre el panel, propone la dirección sugerida desde el remoto y lo cierra', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    workItemsStatusMock.mockResolvedValue({
      configured: null,
      hasToken: false,
      suggestedUrl: 'https://dev.azure.com/org/proyecto',
    });
    renderView({ project });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      screen.getByRole('button', { name: 'Cerrar Azure DevOps' }),
    ).toHaveAttribute('aria-expanded', 'true');
    expect(await screen.findByLabelText('Dirección del proyecto')).toHaveValue(
      'https://dev.azure.com/org/proyecto',
    );

    await user.click(
      screen.getByRole('button', { name: 'Cerrar Azure DevOps' }),
    );
    expect(
      screen.queryByLabelText('Dirección del proyecto'),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      screen.getByRole('button', { name: 'Cerrar Azure DevOps' }),
    ).toBeInTheDocument();
  });

  it('muestra los errores de validación al conectar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    workItemsStatusMock.mockResolvedValueOnce({
      configured: null,
      hasToken: false,
      suggestedUrl: null,
    });
    connectWorkItemsMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: {
        url: 'Escribe la dirección del proyecto en Azure DevOps.',
        token: 'Escribe un token de acceso personal de lectura.',
      },
    });
    renderView({ project });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    await screen.findByLabelText('Dirección del proyecto');
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los campos.',
    );
    expect(
      screen.getByText('Escribe la dirección del proyecto en Azure DevOps.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Escribe un token de acceso personal de lectura.'),
    ).toBeInTheDocument();
    expect(connectWorkItemsMock).toHaveBeenCalledWith('p1', 'azuredevops', {
      url: '',
      email: null,
      token: null,
    });
    expect(startRunMock).not.toHaveBeenCalled();
  });

  it('importa un Bug con adjuntos como petición sin iniciar la ejecución', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    const imported = azureImported();
    workItemsStatusMock.mockResolvedValueOnce(azureConnected());
    searchWorkItemsMock.mockResolvedValueOnce([azureSummary()]);
    getWorkItemMock.mockResolvedValueOnce(imported);
    const { onOpenRun } = renderView({ project });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      await screen.findByText(/org\/proyecto/),
    ).toBeInTheDocument();
    expect(workItemsStatusMock).toHaveBeenCalledWith('p1', 'azuredevops');
    expect(searchWorkItemsMock).toHaveBeenCalledWith(
      'p1',
      'azuredevops',
      '',
      false,
    );
    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    expect(getWorkItemMock).toHaveBeenCalledWith('p1', 'azuredevops', 42);
    expect(
      await screen.findByText(
        'Incluye 2 adjuntos; en la petición se citan sus nombres sin descargarlos.',
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Usar como petición' }),
    );

    const textarea = screen.getByLabelText('¿Qué falla?');
    expect(textarea).toHaveValue(imported.requestText);
    expect(textarea).toHaveFocus();
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
    expect(getRequestDraft('p1')).toBe(imported.requestText);
    expect(getRequestKindDraft('p1')).toBe('bug');
    expect(startRunMock).not.toHaveBeenCalled();
    expect(onOpenRun).not.toHaveBeenCalled();
    expect(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Cerrar Azure DevOps' }),
    ).not.toBeInTheDocument();
  });

  it('pide confirmación antes de sustituir un borrador escrito y respeta Cancelar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1' });
    const imported = azureImported({
      id: 43,
      title: 'Añade envío gratis',
      itemType: 'Task',
      suggestedKind: 'change',
      description: 'Quiere envío gratis.',
      attachments: [],
    });
    setRequestDraft('p1', 'Mi borrador a medias');
    setRequestKindDraft('p1', 'bug');
    workItemsStatusMock.mockResolvedValueOnce(azureConnected());
    searchWorkItemsMock.mockResolvedValueOnce([
      azureSummary({
        id: 43,
        key: '#43',
        title: 'Añade envío gratis',
        itemType: 'Task',
        suggestedKind: 'change',
      }),
    ]);
    getWorkItemMock.mockResolvedValueOnce(imported);
    renderView({ project });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    await user.click(
      await screen.findByRole('button', { name: /#43.*Añade envío gratis/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );

    expect(
      screen.getByText('Ya tienes texto escrito en la petición.'),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué falla?')).toHaveValue(
      'Mi borrador a medias',
    );
    expect(getRequestDraft('p1')).toBe('Mi borrador a medias');

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(
      screen.queryByText('Ya tienes texto escrito en la petición.'),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué falla?')).toHaveValue(
      'Mi borrador a medias',
    );

    await user.click(
      screen.getByRole('button', { name: 'Usar como petición' }),
    );
    await user.click(
      screen.getByRole('button', { name: 'Sustituir petición' }),
    );

    const textarea = screen.getByLabelText('¿Qué quieres cambiar?');
    expect(textarea).toHaveValue(imported.requestText);
    expect(textarea).toHaveFocus();
    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();
    expect(getRequestDraft('p1')).toBe(imported.requestText);
    expect(getRequestKindDraft('p1')).toBe('change');
    expect(startRunMock).not.toHaveBeenCalled();
  });

  it('desconecta Azure DevOps, limpia la etiqueta y refresca el proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      azureDevops: { organization: 'org', project: 'proyecto' },
    });
    const updated = makeProject({ id: 'p1', azureDevops: null });
    workItemsStatusMock.mockResolvedValueOnce(azureConnected());
    searchWorkItemsMock.mockResolvedValueOnce([azureSummary()]);
    const disconnected = {
      configured: null,
      hasToken: false,
      suggestedUrl: 'https://dev.azure.com/org/proyecto',
    };
    disconnectWorkItemsMock.mockResolvedValueOnce(disconnected);
    listProjectsMock.mockResolvedValueOnce([updated]);
    const onProjectUpdated = vi.fn();
    renderView({ project, onProjectUpdated });

    expect(screen.getByText('org/proyecto')).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Desconectar' }));

    await waitFor(() =>
      expect(disconnectWorkItemsMock).toHaveBeenCalledWith(
        'p1',
        'azuredevops',
      ),
    );
    expect(
      await screen.findByLabelText('Dirección del proyecto'),
    ).toHaveValue('https://dev.azure.com/org/proyecto');
    await waitFor(() =>
      expect(onProjectUpdated).toHaveBeenCalledWith(updated),
    );
    expect(screen.queryByText('org/proyecto')).not.toBeInTheDocument();
    expect(startRunMock).not.toHaveBeenCalled();
  });

  it('cierra el panel al cambiar de proyecto', async () => {
    const user = userEvent.setup();
    const first = makeProject({
      id: 'p1',
      azureDevops: { organization: 'org', project: 'proyecto' },
    });
    const second = makeProject({
      id: 'p2',
      azureDevops: { organization: 'otra', project: 'app' },
    });
    workItemsStatusMock.mockResolvedValueOnce(azureConnected());
    searchWorkItemsMock.mockResolvedValueOnce([]);
    const view = renderView({ project: first });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      await screen.findByRole('button', { name: 'Cambiar conexión' }),
    ).toBeInTheDocument();
    expect(
      await screen.findByText('No se encontraron tareas.'),
    ).toBeInTheDocument();

    await view.rerender({ ...view.props, project: second });
    expect(
      screen.queryByRole('button', { name: 'Cerrar Azure DevOps' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText('Dirección del proyecto'),
    ).not.toBeInTheDocument();
    expect(screen.getByText('otra/app')).toBeInTheDocument();
  });
});

describe('ProjectView: Jira', () => {
  it('muestra los dos botones con sus etiquetas y alterna un solo panel sin mezclar estado', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      azureDevops: { organization: 'org', project: 'proyecto' },
      jira: { site: 'equipo', projectKey: 'PROJ', email: 'ana@example.com' },
    });
    workItemsStatusMock.mockImplementation((_id, provider: string) =>
      Promise.resolve(
        provider === 'jira' ? jiraConnected() : azureConnected(),
      ),
    );
    searchWorkItemsMock.mockImplementation((_id, provider: string) =>
      Promise.resolve(
        provider === 'jira' ? [jiraSummary()] : [azureSummary()],
      ),
    );
    renderView({ project });

    expect(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    ).toHaveAttribute('aria-expanded', 'false');
    expect(
      screen.getByRole('button', { name: 'Importar de Jira' }),
    ).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getByText('org/proyecto')).toBeInTheDocument();
    expect(screen.getByText('equipo/PROJ')).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    expect(
      screen.getByRole('button', { name: 'Cerrar Azure DevOps' }),
    ).toHaveAttribute('aria-expanded', 'true');
    expect(
      screen.getByRole('button', { name: 'Importar de Jira' }),
    ).toHaveAttribute('aria-expanded', 'false');
    expect(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText('Correo de Atlassian'),
    ).not.toBeInTheDocument();
    expect(workItemsStatusMock).toHaveBeenCalledWith('p1', 'azuredevops');

    await user.click(screen.getByRole('button', { name: 'Importar de Jira' }));
    expect(
      screen.getByRole('button', { name: 'Cerrar Jira' }),
    ).toHaveAttribute('aria-expanded', 'true');
    expect(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    ).toHaveAttribute('aria-expanded', 'false');
    expect(
      await screen.findByRole('button', { name: /PROJ-12.*El envío falla/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /#42.*El envío falla/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('region', { name: 'Azure DevOps' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Jira' })).toBeInTheDocument();
    expect(workItemsStatusMock).toHaveBeenCalledWith('p1', 'jira');
    expect(searchWorkItemsMock).toHaveBeenCalledWith('p1', 'jira', '', false);

    await user.click(screen.getByRole('button', { name: 'Cerrar Jira' }));
    expect(
      screen.queryByRole('region', { name: 'Jira' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Importar de Jira' }),
    ).toBeInTheDocument();
    expect(screen.getByText('org/proyecto')).toBeInTheDocument();
    expect(screen.getByText('equipo/PROJ')).toBeInTheDocument();
  });

  it('importa un bug de Jira sin borrador como petición sin iniciar la ejecución', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      jira: { site: 'equipo', projectKey: 'PROJ', email: 'ana@example.com' },
    });
    const imported = jiraImported();
    workItemsStatusMock.mockResolvedValueOnce(jiraConnected());
    searchWorkItemsMock.mockResolvedValueOnce([jiraSummary()]);
    getWorkItemMock.mockResolvedValueOnce(imported);
    const { onOpenRun } = renderView({ project });

    await user.click(screen.getByRole('button', { name: 'Importar de Jira' }));
    expect(workItemsStatusMock).toHaveBeenCalledWith('p1', 'jira');
    await user.click(
      await screen.findByRole('button', { name: /PROJ-12.*El envío falla/ }),
    );
    expect(getWorkItemMock).toHaveBeenCalledWith('p1', 'jira', 42);
    expect(await screen.findByText('PROJ-12 · Bug · Active')).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Usar como petición' }),
    );

    const textarea = screen.getByLabelText('¿Qué falla?');
    expect(textarea).toHaveValue(imported.requestText);
    expect(imported.requestText.startsWith('PROJ-12')).toBe(true);
    expect(textarea).toHaveFocus();
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
    expect(getRequestDraft('p1')).toBe(imported.requestText);
    expect(getRequestKindDraft('p1')).toBe('bug');
    expect(startRunMock).not.toHaveBeenCalled();
    expect(onOpenRun).not.toHaveBeenCalled();
    expect(
      screen.queryByRole('region', { name: 'Jira' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Importar de Jira' }),
    ).toBeInTheDocument();
  });

  it('pide confirmación antes de sustituir un borrador al importar un bug de Jira', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      jira: { site: 'equipo', projectKey: 'PROJ', email: 'ana@example.com' },
    });
    const imported = jiraImported();
    setRequestDraft('p1', 'Mi borrador a medias');
    setRequestKindDraft('p1', 'change');
    workItemsStatusMock.mockResolvedValueOnce(jiraConnected());
    searchWorkItemsMock.mockResolvedValueOnce([jiraSummary()]);
    getWorkItemMock.mockResolvedValueOnce(imported);
    renderView({ project });

    await user.click(screen.getByRole('button', { name: 'Importar de Jira' }));
    await user.click(
      await screen.findByRole('button', { name: /PROJ-12.*El envío falla/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );

    expect(
      screen.getByText('Ya tienes texto escrito en la petición.'),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue(
      'Mi borrador a medias',
    );
    expect(getRequestDraft('p1')).toBe('Mi borrador a medias');

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(
      screen.queryByText('Ya tienes texto escrito en la petición.'),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue(
      'Mi borrador a medias',
    );

    await user.click(
      screen.getByRole('button', { name: 'Usar como petición' }),
    );
    await user.click(
      screen.getByRole('button', { name: 'Sustituir petición' }),
    );

    const textarea = screen.getByLabelText('¿Qué falla?');
    expect(textarea).toHaveValue(imported.requestText);
    expect(textarea).toHaveFocus();
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeChecked();
    expect(getRequestDraft('p1')).toBe(imported.requestText);
    expect(getRequestKindDraft('p1')).toBe('bug');
    expect(startRunMock).not.toHaveBeenCalled();
    expect(
      screen.queryByRole('region', { name: 'Jira' }),
    ).not.toBeInTheDocument();
  });

  it('desconecta Jira sin cambiar la etiqueta de Azure DevOps', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      azureDevops: { organization: 'org', project: 'proyecto' },
      jira: { site: 'equipo', projectKey: 'PROJ', email: 'ana@example.com' },
    });
    const disconnected = {
      configured: null,
      hasToken: false,
      suggestedUrl: 'https://equipo.atlassian.net/browse/PROJ',
    };
    workItemsStatusMock.mockResolvedValueOnce(jiraConnected());
    searchWorkItemsMock.mockResolvedValueOnce([jiraSummary()]);
    disconnectWorkItemsMock.mockResolvedValueOnce(disconnected);
    renderView({ project });

    expect(screen.getByText('org/proyecto')).toBeInTheDocument();
    expect(screen.getByText('equipo/PROJ')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Importar de Jira' }));
    expect(
      await screen.findByRole('button', { name: /PROJ-12.*El envío falla/ }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Desconectar' }));

    await waitFor(() =>
      expect(disconnectWorkItemsMock).toHaveBeenCalledWith('p1', 'jira'),
    );
    await waitFor(() =>
      expect(screen.queryByText('equipo/PROJ')).not.toBeInTheDocument(),
    );
    expect(screen.getByText('org/proyecto')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    ).toBeInTheDocument();
  });
});

describe('ProjectView: proyecto nuevo', () => {
  it('oculta tipo, rama y avisos de comprobaciones y envía project con revisión completa por defecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Nueva tienda', fresh: true });
    startRunMock.mockResolvedValueOnce('r1');
    const { onOpenRun } = renderView({ project });

    expect(screen.queryByRole('radio', { name: 'Cambio' })).not.toBeInTheDocument();
    expect(screen.queryByRole('radio', { name: 'Bug' })).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Partir de')).not.toBeInTheDocument();
    expect(
      screen.queryByText(
        'Este proyecto no tiene comprobaciones: el cambio no se verificará.',
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText('Rama habitual: main. Proyecto nuevo'),
    ).toBeInTheDocument();

    const textarea = screen.getByLabelText('¿Qué quieres construir?');
    expect(textarea).toHaveAttribute(
      'placeholder',
      'Cuenta qué quieres construir, para quién y qué debe hacer la primera versión. Si tienes decidida la tecnología, dila.',
    );
    expect(
      screen.getByText(
        'Propondrá la tecnología, la estructura y los comandos. No se ejecuta nada hasta que lo apruebes.',
      ),
    ).toBeInTheDocument();
    expect(textarea.getAttribute('aria-describedby')).toContain(
      'request-project-hint',
    );
    expect(screen.getByRole('radio', { name: 'Completa' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Rápida' })).not.toBeChecked();

    await user.type(textarea, 'Una tienda para vender café');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Una tienda para vender café',
        'project',
        'full',
        null,
        null,
        null,
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
    expect(getRequestKindDraft('p1')).toBe('change');
  });

  it('respeta la revisión guardada en el borrador', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', fresh: true });
    setRequestDepthDraft('p1', 'quick');
    startRunMock.mockResolvedValueOnce('r1');
    renderView({ project });

    expect(screen.getByRole('radio', { name: 'Rápida' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Completa' })).not.toBeChecked();
    await user.type(
      screen.getByLabelText('¿Qué quieres construir?'),
      'Un blog',
    );
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        'p1',
        'Un blog',
        'project',
        'quick',
        null,
        null,
        null,
      ),
    );
  });

  it('la importación en un proyecto nuevo solo rellena el texto', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      fresh: true,
      azureDevops: { organization: 'org', project: 'proyecto' },
    });
    const imported = azureImported();
    workItemsStatusMock.mockResolvedValueOnce(azureConnected());
    searchWorkItemsMock.mockResolvedValueOnce([azureSummary()]);
    getWorkItemMock.mockResolvedValueOnce(imported);
    renderView({ project });

    await user.click(
      screen.getByRole('button', { name: 'Importar de Azure DevOps' }),
    );
    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );

    const textarea = screen.getByLabelText('¿Qué quieres construir?');
    expect(textarea).toHaveValue(imported.requestText);
    expect(getRequestDraft('p1')).toBe(imported.requestText);
    expect(getRequestKindDraft('p1')).toBe('change');
    expect(screen.queryByRole('radio', { name: 'Bug' })).not.toBeInTheDocument();
    expect(startRunMock).not.toHaveBeenCalled();
  });

  it('al dejar de ser nuevo vuelve el selector normal', async () => {
    const project = makeProject({ id: 'p1', fresh: true });
    const view = renderView({ project });
    expect(screen.queryByRole('radio', { name: 'Bug' })).not.toBeInTheDocument();

    await view.rerender({
      ...view.props,
      project: makeProject({ id: 'p1', fresh: false }),
    });

    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Bug' })).toBeInTheDocument();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toBeInTheDocument();
    expect(screen.getByLabelText('Partir de')).toBeInTheDocument();
  });
});
