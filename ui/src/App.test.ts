import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { getRequestDraft, setRequestDraft } from './lib/drafts';
import { resetModels } from './lib/models.svelte';
import {
  defaultModelLists,
  makeProject,
  makeRunSummary,
} from './test/fixtures';
import type { CommandSuggestion, Project, RunList } from './lib/api';

const {
  listProjectsMock,
  pickFolderMock,
  addProjectMock,
  createProjectMock,
  listRunsMock,
  startRunMock,
  getRunMock,
  runEventsMock,
  detectAgentsMock,
  projectBranchesMock,
  updateProjectMock,
  removeProjectMock,
  suggestCommandsMock,
  listModelsMock,
  projectUsageMock,
  driftStateMock,
  projectSkillsMock,
  saveAgentMock,
} = vi.hoisted(() => ({
  listProjectsMock: vi.fn(),
  pickFolderMock: vi.fn(),
  addProjectMock: vi.fn(),
  createProjectMock: vi.fn(),
  listRunsMock: vi.fn(),
  startRunMock: vi.fn(),
  getRunMock: vi.fn(),
  runEventsMock: vi.fn(),
  detectAgentsMock: vi.fn(),
  projectBranchesMock: vi.fn(),
  updateProjectMock: vi.fn(),
  removeProjectMock: vi.fn(),
  suggestCommandsMock: vi.fn(),
  listModelsMock: vi.fn(),
  projectUsageMock: vi.fn(),
  driftStateMock: vi.fn(),
  projectSkillsMock: vi.fn(),
  saveAgentMock: vi.fn(),
}));

vi.mock('./lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./lib/api')>();
  return {
    ...actual,
    listProjects: listProjectsMock,
    pickFolder: pickFolderMock,
    addProject: addProjectMock,
    createProject: createProjectMock,
    listRuns: listRunsMock,
    startRun: startRunMock,
    getRun: getRunMock,
    runEvents: runEventsMock,
    detectAgents: detectAgentsMock,
    projectBranches: projectBranchesMock,
    updateProject: updateProjectMock,
    removeProject: removeProjectMock,
    suggestCommands: suggestCommandsMock,
    listModels: listModelsMock,
    projectUsage: projectUsageMock,
    driftState: driftStateMock,
    projectSkills: projectSkillsMock,
    saveAgent: saveAgentMock,
  };
});

vi.mock('./lib/RunView.svelte', async () => {
  const stub = await import('./test/RunViewStub.svelte');
  return { default: stub.default };
});

import App from './App.svelte';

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
    await Promise.resolve();
    await Promise.resolve();
  });
}

function setWidth(width: number) {
  Object.defineProperty(window, 'innerWidth', {
    configurable: true,
    writable: true,
    value: width,
  });
  window.dispatchEvent(new Event('resize'));
}

beforeEach(() => {
  localStorage.clear();
  localStorage.removeItem('harness-openspec:drafts');
  setWidth(1024);
  listProjectsMock.mockReset();
  pickFolderMock.mockReset();
  addProjectMock.mockReset();
  createProjectMock.mockReset();
  listRunsMock.mockReset();
  startRunMock.mockReset();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  detectAgentsMock.mockReset();
  projectBranchesMock.mockReset();
  updateProjectMock.mockReset();
  removeProjectMock.mockReset();
  suggestCommandsMock.mockReset();
  listModelsMock.mockReset();
  projectUsageMock.mockReset();
  driftStateMock.mockReset();
  projectSkillsMock.mockReset();
  saveAgentMock.mockReset();
  resetModels();

  listProjectsMock.mockResolvedValue([]);
  pickFolderMock.mockResolvedValue(null);
  listRunsMock.mockResolvedValue({ items: [], warnings: [] });
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
  detectAgentsMock.mockResolvedValue([]);
  projectBranchesMock.mockResolvedValue({
    branches: ['main', 'dev'],
    current: 'main',
  });
  suggestCommandsMock.mockResolvedValue({ setup: [], checks: [] });
  listModelsMock.mockResolvedValue(defaultModelLists());
  projectSkillsMock.mockResolvedValue({ available: [], active: [] });
  saveAgentMock.mockResolvedValue([]);
});

afterEach(() => {
  vi.useRealTimers();
  setWidth(1024);
});

describe('App', () => {
  it('sin proyectos explica la app con tres pasos y ofrece añadir proyecto', async () => {
    render(App);

    const heading = await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    expect(heading).toBeInTheDocument();
    const main = screen.getByRole('main');
    const icon = main.querySelector('img');
    expect(icon).not.toBeNull();
    expect(icon).toHaveAttribute('alt', '');
    expect(icon).toHaveAttribute('width', '96');
    expect(icon).toHaveAttribute('height', '96');
    expect(icon?.getAttribute('src')).not.toBe('');
    expect(
      icon!.compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).not.toBe(0);
    expect(main).toHaveTextContent(/tú decides antes de que llegue nada a tu repositorio/);
    expect(main).toHaveTextContent('Añades un proyecto git');
    expect(main).toHaveTextContent('Lees el plan');
    expect(main).toHaveTextContent('recibes una rama nueva, sin push ni merge.');
    expect(
      within(main).getByRole('button', { name: 'Añadir proyecto' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('navigation', { name: 'Navegación principal' }),
    ).toBeInTheDocument();
    expect(listRunsMock).toHaveBeenCalledTimes(1);
    expect(listRunsMock.mock.calls[0]).toEqual([]);
  });

  it('cancelar el selector de carpeta no es un error', async () => {
    const user = userEvent.setup();
    render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    pickFolderMock.mockResolvedValueOnce(null);

    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Añadir proyecto',
      }),
    );

    await waitFor(() => expect(pickFolderMock).toHaveBeenCalledTimes(1));
    expect(addProjectMock).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(
      screen.getByRole('heading', {
        name: 'Cambia tus proyectos sin usar la terminal',
      }),
    ).toBeInTheDocument();
  });

  it('explica por qué no se puede añadir una carpeta sin repositorio', async () => {
    const user = userEvent.setup();
    render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    pickFolderMock.mockResolvedValueOnce('/tmp/no-repo');
    addProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'La carpeta seleccionada no es un repositorio git.',
    });

    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Añadir proyecto',
      }),
    );

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'La carpeta seleccionada no es un repositorio git.',
    );
    expect(addProjectMock).toHaveBeenCalledWith('/tmp/no-repo');
    expect(
      screen.queryByRole('button', { name: 'Tienda' }),
    ).not.toBeInTheDocument();
  });

  it('tras un alta nueva abre la configuración con la detección en marcha', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    const pendingDetection = deferred<CommandSuggestion>();
    suggestCommandsMock.mockReturnValueOnce(pendingDetection.promise);
    render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    pickFolderMock.mockResolvedValueOnce('/tmp/tienda');
    addProjectMock.mockResolvedValueOnce({ project, existing: false });

    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Añadir proyecto',
      }),
    );

    expect(
      await screen.findByRole('heading', { name: 'Configuración', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Volver a Tienda' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Tienda' }),
    ).toHaveAttribute('aria-current', 'page');
    expect(suggestCommandsMock).toHaveBeenCalledWith('p1');
    expect(
      screen.getByRole('button', { name: 'Detectando…' }),
    ).toBeDisabled();

    pendingDetection.resolve({
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 1'),
    ).toHaveValue('npm test');
    expect(updateProjectMock).not.toHaveBeenCalled();
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      await screen.findByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
  });

  it('al añadir otro proyecto desde la vista de un proyecto abre su configuración', async () => {
    const user = userEvent.setup();
    const existing = makeProject({ id: 'p1', name: 'Tienda' });
    const added = makeProject({
      id: 'p2',
      name: 'Blog',
      config: { ...makeProject().config, baseBranch: 'main' },
    });
    listProjectsMock.mockResolvedValueOnce([existing]);
    pickFolderMock.mockResolvedValueOnce('/tmp/blog');
    addProjectMock.mockResolvedValueOnce({ project: added, existing: false });
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Añadir proyecto' }));

    expect(
      await screen.findByRole('heading', { name: 'Configuración', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Volver a Blog' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Blog' }),
    ).toHaveAttribute('aria-current', 'page');
  });

  it('un proyecto repetido abre el existente y no lo duplica ni detecta', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    pickFolderMock.mockResolvedValueOnce('/tmp/tienda/subcarpeta');
    addProjectMock.mockResolvedValueOnce({ project, existing: true });
    render(App);

    const existing = await screen.findByRole('button', { name: 'Tienda' });
    await user.click(existing);
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Añadir proyecto' }),
    );

    await waitFor(() =>
      expect(addProjectMock).toHaveBeenCalledWith('/tmp/tienda/subcarpeta'),
    );
    expect(
      screen.getAllByRole('button', { name: 'Tienda' }),
    ).toHaveLength(1);
    expect(
      screen.getByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Configuración', level: 1 }),
    ).not.toBeInTheDocument();
    expect(suggestCommandsMock).not.toHaveBeenCalled();
  });

  it('navega entre proyecto y agentes con estado propio', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Agentes y cuentas' }),
    );
    expect(
      await screen.findByRole('heading', {
        name: 'Agentes y cuentas',
        level: 1,
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Agentes y cuentas' }),
    ).toHaveAttribute('aria-current', 'page');
    await waitFor(() => expect(detectAgentsMock).toHaveBeenCalled());

    await user.click(screen.getByRole('button', { name: 'Tienda' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
  });

  it('al enviar una petición borra el borrador y abre su ejecución', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    setRequestDraft(project.id, 'Borrador recuperado');
    startRunMock.mockResolvedValueOnce('r1');
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    const textarea = await screen.findByLabelText('¿Qué quieres cambiar?');
    expect(textarea).toHaveValue('Borrador recuperado');

    const callsBeforeStart = listRunsMock.mock.calls.length;
    await user.clear(textarea);
    await user.type(textarea, 'Añade envío gratis');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    expect(
      await screen.findByRole('heading', { name: 'Ejecución', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByText('Ejecución r1')).toBeInTheDocument();
    expect(screen.getByText('Proyecto Tienda')).toBeInTheDocument();
    expect(getRequestDraft(project.id)).toBe('');
    expect(listRunsMock.mock.calls.length).toBeGreaterThan(callsBeforeStart);
  });

  it('al quitar el único proyecto vuelve a la bienvenida', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    removeProjectMock.mockResolvedValueOnce(undefined);
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    await screen.findByRole('heading', { name: 'Configuración', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Quitar proyecto' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Quitar' }));

    await waitFor(() =>
      expect(removeProjectMock).toHaveBeenCalledWith(project.id),
    );
    expect(
      await screen.findByRole('heading', {
        name: 'Cambia tus proyectos sin usar la terminal',
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Tienda' }),
    ).not.toBeInTheDocument();
  });

  it('al quitar un proyecto con otros abre el de la ejecución más reciente que queda', async () => {
    const user = userEvent.setup();
    const tienda = makeProject({ id: 'p1', name: 'Tienda' });
    const blog = makeProject({ id: 'p2', name: 'Blog' });
    const ariadna = makeProject({ id: 'p3', name: 'Ariadna' });
    listProjectsMock.mockResolvedValueOnce([tienda, blog, ariadna]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r3',
          projectId: 'p3',
          request: 'De Ariadna',
          phase: { name: 'delivered' },
          createdAt: '2026-12-24T12:00:00Z',
        }),
        makeRunSummary({
          id: 'r2',
          projectId: 'p2',
          request: 'De Blog',
          phase: { name: 'delivered' },
          createdAt: '2026-12-24T11:00:00Z',
        }),
      ],
      warnings: [],
    });
    removeProjectMock.mockResolvedValueOnce(undefined);
    render(App);

    expect(
      await screen.findByRole('heading', { name: 'Ariadna', level: 1 }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    await user.click(screen.getByRole('button', { name: 'Quitar proyecto' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Quitar' }));

    expect(
      await screen.findByRole('heading', { name: 'Blog', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Ariadna' }),
    ).not.toBeInTheDocument();
  });

  it('muestra el error de lectura de proyectos y permite reintentar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockReset();
    listProjectsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo leer projects.json.',
    });
    listProjectsMock.mockResolvedValueOnce([project]);
    render(App);

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo leer projects.json.',
    );
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(
      await screen.findByRole('button', { name: 'Tienda' }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
  });

  it('abre el proyecto de la ejecución más reciente al arrancar; sin ejecuciones, el primero', async () => {
    const tienda = makeProject({ id: 'p1', name: 'Tienda' });
    const blog = makeProject({ id: 'p2', name: 'Blog' });
    listProjectsMock.mockResolvedValueOnce([tienda, blog]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Reciente',
          phase: { name: 'delivered' },
          createdAt: '2026-12-24T12:00:00Z',
        }),
      ],
      warnings: [],
    });
    const first = render(App);
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    first.unmount();

    listProjectsMock.mockResolvedValueOnce([tienda, blog]);
    listRunsMock.mockResolvedValueOnce({ items: [], warnings: [] });
    render(App);
    expect(
      await screen.findByRole('heading', { name: 'Blog', level: 1 }),
    ).toBeInTheDocument();
  });

  it('mantiene la lista de ejecuciones en la vista del proyecto sin que la vista consulte', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Cambio pendiente',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);

    expect(
      await screen.findAllByText('Cambio pendiente'),
    ).not.toHaveLength(0);
    await userEvent.setup().click(
      await screen.findByRole('button', { name: 'Tienda' }),
    );
    expect(screen.getAllByText('Cambio pendiente').length).toBeGreaterThan(0);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(listRunsMock).toHaveBeenCalledTimes(1);
    expect(listRunsMock.mock.calls[0]).toEqual([]);
  });

  it('trata la solicitud de ayuda desde una ejecución y abre la configuración del proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Ayuda de preparación',
          phase: { name: 'needsHelp' },
          working: false,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);

    const nav = screen.getByRole('navigation', {
      name: 'Navegación principal',
    });
    await user.click(
      await within(nav).findByRole('button', { name: /Ayuda de preparación/ }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Ejecución', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByText('Proyecto Tienda')).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', {
        name: 'Abrir configuración del proyecto',
      }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Configuración', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Volver a Tienda' }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Nombre')).toHaveValue('Tienda');
  });

  it('conserva la detección sin guardar y no la repite al navegar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    pickFolderMock.mockResolvedValueOnce('/tmp/tienda');
    addProjectMock.mockResolvedValueOnce({ project, existing: false });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: ['npm ci'],
      checks: [],
    });

    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Añadir proyecto',
      }),
    );
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      await screen.findByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Este proyecto no tiene comprobaciones: el cambio no se verificará.',
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Abrir configuración' }));
    expect(
      await screen.findByRole('heading', { name: 'Configuración', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(
      screen.getByRole('button', { name: 'Agentes y cuentas' }),
    );
    await screen.findByRole('heading', {
      name: 'Agentes y cuentas',
      level: 1,
    });
    await user.click(screen.getByRole('button', { name: 'Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    await waitFor(() => expect(suggestCommandsMock).toHaveBeenCalledTimes(1));
  });

  it('guarda la configuración, actualiza el proyecto y vuelve al proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    updateProjectMock.mockImplementation(async (value: Project) => value);
    render(App);

    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Tienda nueva');
    const callsBeforeSave = listRunsMock.mock.calls.length;
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    expect(await screen.findByText('Cambios guardados.')).toBeInTheDocument();
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(listRunsMock.mock.calls.length).toBeGreaterThan(callsBeforeSave);

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda nueva' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda nueva', level: 1 }),
    ).toBeInTheDocument();
  });

  it('abrir la configuración desde una ejecución no repite la detección', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    startRunMock.mockResolvedValueOnce('r1');
    suggestCommandsMock.mockResolvedValueOnce({
      setup: ['npm ci'],
      checks: [],
    });
    render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    pickFolderMock.mockResolvedValueOnce('/tmp/tienda');
    addProjectMock.mockResolvedValueOnce({ project, existing: false });

    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Añadir proyecto',
      }),
    );
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Cambio');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    expect(
      await screen.findByRole('heading', { name: 'Ejecución', level: 1 }),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', {
        name: 'Abrir configuración del proyecto',
      }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Configuración', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    await waitFor(() => expect(suggestCommandsMock).toHaveBeenCalledTimes(1));
  });

  it('refresca cada 2 s solo mientras alguna trabaja y sin solapar consultas', async () => {
    vi.useFakeTimers();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'En marcha',
          phase: { name: 'implementing', task: 1, attempt: 1 },
          working: true,
          taskCount: 3,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    await flushMicrotasks();

    expect(listRunsMock).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText('Implementa la tarea 2 de 3'),
    ).toBeInTheDocument();

    const pending = deferred<RunList>();
    listRunsMock.mockReturnValueOnce(pending.promise);
    await vi.advanceTimersByTimeAsync(2000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(8000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    pending.resolve({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'En marcha',
          phase: { name: 'implementing', task: 1, attempt: 1 },
          working: false,
          taskCount: 3,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    await flushMicrotasks();

    await vi.advanceTimersByTimeAsync(8000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);
  });

  it('no programa temporizadores si ninguna ejecución trabaja', async () => {
    vi.useFakeTimers();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Espera',
          phase: { name: 'awaitingSpec' },
          working: false,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    await flushMicrotasks();

    expect(listRunsMock).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(8000);
    expect(listRunsMock).toHaveBeenCalledTimes(1);
  });

  it('no deja temporizadores vivos al desmontar', async () => {
    vi.useFakeTimers();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'En marcha',
          phase: { name: 'preparing' },
          working: true,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    const view = render(App);
    await flushMicrotasks();
    expect(listRunsMock).toHaveBeenCalledTimes(1);

    view.unmount();
    await vi.advanceTimersByTimeAsync(8000);
    expect(listRunsMock).toHaveBeenCalledTimes(1);
  });

  it('consulta de nuevo al volver el foco a la ventana', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({ items: [], warnings: [] });
    render(App);
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    expect(listRunsMock).toHaveBeenCalledTimes(1);

    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Llegó con el foco',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    window.dispatchEvent(new Event('focus'));

    expect(
      (await screen.findAllByText('Llegó con el foco')).length,
    ).toBeGreaterThan(0);
    expect(listRunsMock).toHaveBeenCalledTimes(2);
  });

  it('al empezar una corrección abre la ejecución nueva en el mismo proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValue({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Ejecución uno',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    const nav = screen.getByRole('navigation', {
      name: 'Navegación principal',
    });
    await user.click(
      await within(nav).findByRole('button', { name: /Ejecución uno/ }),
    );
    await screen.findByText('Ejecución r1');

    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );
    expect(await screen.findByText('Ejecución r-nueva')).toBeInTheDocument();
    expect(listRunsMock).toHaveBeenCalledTimes(2);
  });

  it('un aviso durante una consulta la repite al terminar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Ejecución uno',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);

    const nav = screen.getByRole('navigation', {
      name: 'Navegación principal',
    });
    await user.click(
      await within(nav).findByRole('button', { name: /Ejecución uno/ }),
    );
    await screen.findByRole('heading', { name: 'Ejecución', level: 1 });

    const first = deferred<RunList>();
    listRunsMock.mockReturnValueOnce(first.promise);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Ejecución uno',
          phase: { name: 'awaitingResult' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });

    await user.click(screen.getByRole('button', { name: 'Avisar cambio' }));
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    await user.click(screen.getByRole('button', { name: 'Avisar cambio' }));
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    first.resolve({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Ejecución uno',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    await flushMicrotasks();

    expect(listRunsMock).toHaveBeenCalledTimes(3);
    expect(
      await screen.findByRole('button', {
        name: /Ejecución uno.*Revisa el resultado/,
      }),
    ).toBeInTheDocument();
  });

  it('una respuesta antigua no pisa a una nueva', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({ items: [], warnings: [] });
    render(App);
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });

    const oldRequest = deferred<RunList>();
    const newRequest = deferred<RunList>();
    listRunsMock.mockReturnValueOnce(oldRequest.promise);
    listRunsMock.mockReturnValueOnce(newRequest.promise);
    listRunsMock.mockResolvedValue({ items: [], warnings: [] });

    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('focus'));
    expect(listRunsMock).toHaveBeenCalledTimes(3);

    newRequest.resolve({
      items: [
        makeRunSummary({
          id: 'r2',
          projectId: 'p1',
          request: 'Respuesta nueva',
          phase: { name: 'delivered' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    await flushMicrotasks();
    expect(screen.getAllByText('Respuesta nueva').length).toBeGreaterThan(0);

    oldRequest.resolve({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Respuesta vieja',
          phase: { name: 'delivered' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    await flushMicrotasks();

    expect(screen.getAllByText('Respuesta nueva').length).toBeGreaterThan(0);
    expect(screen.queryByText('Respuesta vieja')).not.toBeInTheDocument();
  });

  it('un fallo conserva la lista anterior y se explica en la pantalla del proyecto', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Se conserva',
          phase: { name: 'awaitingSpec' },
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    expect(
      (await screen.findAllByText('Se conserva')).length,
    ).toBeGreaterThan(0);

    listRunsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer las ejecuciones.',
    });
    window.dispatchEvent(new Event('focus'));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudieron leer las ejecuciones.',
    );
    expect(screen.getAllByText('Se conserva').length).toBeGreaterThan(0);
  });

  it('muestra los avisos de ejecuciones ilegibles en la pantalla del proyecto', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [],
      warnings: ['se omite la ejecución rota'],
    });
    render(App);

    expect(
      await screen.findByText('se omite la ejecución rota'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Hay ejecuciones que no se pueden leer:'),
    ).toBeInTheDocument();
  });

  it('en ventana estrecha el menú abre la barra lateral con el resto inerte, Escape la cierra y elegir enfoca el título', async () => {
    const user = userEvent.setup();
    setWidth(640);
    const tienda = makeProject({ id: 'p1', name: 'Tienda' });
    const blog = makeProject({ id: 'p2', name: 'Blog' });
    listProjectsMock.mockResolvedValueOnce([tienda, blog]);
    render(App);

    await screen.findByRole('heading', { name: 'Blog', level: 1 });
    expect(
      screen.queryByRole('navigation', { name: 'Navegación principal' }),
    ).not.toBeInTheDocument();
    const menu = screen.getByRole('button', { name: 'Menú' });
    expect(menu).toBeInTheDocument();
    expect(document.querySelector('.titlebar')).not.toBeNull();
    expect(document.querySelector('.titlebar')?.closest('.content')).toBeNull();

    await user.click(menu);
    expect(
      screen.getByRole('navigation', { name: 'Navegación principal' }),
    ).toBeInTheDocument();
    expect(document.querySelector('main')).toHaveAttribute('inert');

    await user.keyboard('{Escape}');
    expect(
      screen.queryByRole('navigation', { name: 'Navegación principal' }),
    ).not.toBeInTheDocument();
    expect(document.querySelector('main')).not.toHaveAttribute('inert');
    expect(screen.getByRole('button', { name: 'Menú' })).toHaveFocus();

    await user.click(screen.getByRole('button', { name: 'Menú' }));
    await user.click(
      within(
        screen.getByRole('navigation', { name: 'Navegación principal' }),
      ).getByRole('button', { name: 'Tienda' }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toHaveFocus();
    expect(
      screen.queryByRole('navigation', { name: 'Navegación principal' }),
    ).not.toBeInTheDocument();
  });

  it('en ventana estrecha se vuelve al proyecto desde una ejecución', async () => {
    const user = userEvent.setup();
    setWidth(640);
    listProjectsMock.mockResolvedValueOnce([
      makeProject({ id: 'p1', name: 'Tienda' }),
    ]);
    listRunsMock.mockResolvedValue({
      items: [
        makeRunSummary({ id: 'r1', projectId: 'p1', request: 'Envío gratis' }),
      ],
      warnings: [],
    });
    render(App);
    await user.click(await screen.findByText('Envío gratis'));
    await screen.findByRole('heading', { name: 'Ejecución', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
  });

  it('muestra la decisión pendiente de otro proyecto marcada en la barra lateral y permite abrirla', async () => {
    const user = userEvent.setup();
    const tienda = makeProject({ id: 'p1', name: 'Tienda' });
    const blog = makeProject({ id: 'p2', name: 'Blog' });
    listProjectsMock.mockResolvedValueOnce([tienda, blog]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Trabajo local',
          phase: { name: 'drafting' },
          working: true,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });

    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r2',
          projectId: 'p2',
          request: 'Decisión de Blog',
          kind: 'bug',
          phase: { name: 'awaitingSpec' },
          working: false,
          createdAt: new Date().toISOString(),
        }),
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Trabajo local',
          phase: { name: 'drafting' },
          working: true,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    window.dispatchEvent(new Event('focus'));

    const nav = screen.getByRole('navigation', {
      name: 'Navegación principal',
    });
    const decision = await within(nav).findByRole('button', {
      name: /Decisión de Blog/,
    });
    expect(decision).toHaveTextContent('Bug, Revisa la propuesta');
    expect(decision.querySelector('.run-dot')).toHaveAttribute(
      'data-state',
      'waiting',
    );

    await user.click(decision);
    expect(
      await screen.findByRole('heading', { name: 'Ejecución', level: 1 }),
    ).toBeInTheDocument();
    expect(screen.getByText('Ejecución r2')).toBeInTheDocument();
    expect(screen.getByText('Proyecto Blog')).toBeInTheDocument();
  });

  it('una propuesta recién redactada sustituye a la petición en la barra lateral y en la lista del proyecto', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Petición inicial',
          title: null,
          phase: { name: 'drafting' },
          working: true,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    render(App);
    await waitFor(() =>
      expect(screen.getAllByText('Petición inicial')).toHaveLength(2),
    );

    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Petición inicial',
          title: 'Título de la propuesta',
          phase: { name: 'awaitingSpec' },
          working: false,
          createdAt: new Date().toISOString(),
        }),
      ],
      warnings: [],
    });
    window.dispatchEvent(new Event('focus'));

    await waitFor(() =>
      expect(screen.getAllByText('Título de la propuesta')).toHaveLength(2),
    );
    expect(screen.queryByText('Petición inicial')).not.toBeInTheDocument();
  });
});

describe('App: uso', () => {
  it('abre el uso con el proyecto resaltado y vuelve a él', async () => {
    const user = userEvent.setup();
    listProjectsMock.mockResolvedValue([makeProject({ name: 'Tienda' })]);
    projectUsageMock.mockResolvedValue({
      report: { runs: 0, mixedRuns: 0, implementers: [], models: [] },
      warnings: [],
    });
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Uso' }));
    expect(
      await screen.findByRole('heading', { name: 'Uso de Tienda' }),
    ).toBeInTheDocument();
    expect(
      document.querySelector('[aria-current="page"]'),
    ).toHaveTextContent('Tienda');

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      screen.getByRole('button', { name: 'Configuración' }),
    ).toBeInTheDocument();
  });
});

describe('App: especificaciones', () => {
  it('abre el proyecto con la petición preparada y el foco en el texto', async () => {
    const user = userEvent.setup();
    localStorage.clear();
    listProjectsMock.mockResolvedValue([makeProject({ name: 'Tienda' })]);
    driftStateMock.mockResolvedValue({
      working: false,
      done: 0,
      total: 0,
      stale: false,
      lastError: null,
      report: {
        createdAt: new Date().toISOString(),
        branch: 'main',
        commit: '0123456789abcdef',
        choice: { cli: 'claude', model: 'claude-opus-5-6' },
        calls: [],
        capabilities: [
          {
            name: 'cesta',
            requirements: 1,
            error: null,
            differences: [
              {
                requirement: 'Envío gratis',
                kind: 'deviation',
                priority: 'high',
                summary: 'El límite es otro',
                evidence: [],
                action: 'code',
              },
            ],
          },
        ],
      },
    });
    render(App);

    await user.click(
      await screen.findByRole('button', { name: 'Especificaciones' }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Especificaciones de Tienda' }),
    ).toBeInTheDocument();
    expect(
      document.querySelector('[aria-current="page"]'),
    ).toHaveTextContent('Tienda');

    await user.click(
      await screen.findByRole('button', {
        name: 'Corregir el código (recomendado)',
      }),
    );

    const input = await screen.findByLabelText('¿Qué falla?');
    expect(input).toHaveValue(
      'El código no cumple el requisito «Envío gratis» de la especificación «cesta»: El límite es otro. Corrige el código para que lo cumpla.',
    );
    await waitFor(() => expect(input).toHaveFocus());
    expect(startRunMock).not.toHaveBeenCalled();
  });
});

describe('App: agentes del proyecto', () => {
  it('abre los agentes con el proyecto resaltado, guarda uno y vuelve al proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    const created = {
      id: 'g1',
      name: 'UI',
      instructions: 'Haz interfaz.',
      kind: 'implementer' as const,
      paths: ['ui/'],
      stages: [],
      choice: null,
      skills: [],
    };
    listProjectsMock.mockResolvedValue([project]);
    saveAgentMock.mockResolvedValue([created]);
    render(App);

    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Agentes' }));
    expect(
      await screen.findByRole('heading', {
        name: 'Agentes de Tienda',
        level: 1,
      }),
    ).toBeInTheDocument();
    expect(
      document.querySelector('[aria-current="page"]'),
    ).toHaveTextContent('Tienda');

    await user.click(screen.getByRole('button', { name: 'Crear agente' }));
    await user.type(screen.getByLabelText('Nombre'), 'UI');
    await user.type(screen.getByLabelText('Instrucciones'), 'Haz interfaz.');
    await user.click(screen.getByRole('radio', { name: 'Implementar' }));
    await user.type(screen.getByLabelText('Rutas'), 'ui/');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await screen.findByRole('article', { name: 'UI' });

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    const block = screen.getByRole('group', { name: 'Agentes' });
    expect(
      within(block).getByRole('checkbox', { name: 'UI' }),
    ).toBeChecked();
  });
});

describe('App: skills', () => {
  it('abre las skills con el proyecto resaltado y vuelve a él', async () => {
    const user = userEvent.setup();
    listProjectsMock.mockResolvedValue([makeProject({ name: 'Tienda' })]);
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Skills' }));
    expect(
      await screen.findByRole('heading', { name: 'Skills de Tienda' }),
    ).toBeInTheDocument();
    expect(
      document.querySelector('[aria-current="page"]'),
    ).toHaveTextContent('Tienda');
    expect(projectSkillsMock).toHaveBeenCalledWith('20261224-101112-a1b2');

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(
      screen.getByRole('button', { name: 'Configuración' }),
    ).toBeInTheDocument();
  });
});

describe('App: crear proyecto', () => {
  it('desde la bienvenida crea el proyecto, lo abre y enfoca la petición', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p9', name: 'Tienda', fresh: true });
    listProjectsMock.mockResolvedValueOnce([]);
    pickFolderMock.mockResolvedValueOnce('/tmp/proyectos');
    createProjectMock.mockResolvedValueOnce(project);
    render(App);

    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });
    const main = screen.getByRole('main');
    expect(
      within(main).getByRole('button', { name: 'Añadir proyecto' }),
    ).toBeInTheDocument();
    await user.click(
      within(main).getByRole('button', { name: 'Crear proyecto' }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Crear proyecto', level: 1 }),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText('Nombre'), 'Tienda');
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    await user.click(
      within(screen.getByRole('main')).getByRole('button', {
        name: 'Crear proyecto',
      }),
    );

    expect(createProjectMock).toHaveBeenCalledWith('/tmp/proyectos', 'Tienda');
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Tienda' }),
    ).toHaveAttribute('aria-current', 'page');
    const textarea = await screen.findByLabelText('¿Qué quieres construir?');
    await waitFor(() => expect(textarea).toHaveFocus());
  });

  it('desde la barra lateral abre el formulario y Cancelar vuelve al proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    render(App);

    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Crear proyecto' }));
    expect(
      await screen.findByRole('heading', { name: 'Crear proyecto', level: 1 }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(createProjectMock).not.toHaveBeenCalled();
  });
});
