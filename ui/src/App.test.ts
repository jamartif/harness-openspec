import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { getRequestDraft, setRequestDraft } from './lib/drafts';
import {
  makeProject,
  makeRun,
  makeRunDetails,
  makeRunSummary,
} from './test/fixtures';

const {
  listProjectsMock,
  pickFolderMock,
  addProjectMock,
  listRunsMock,
  startRunMock,
  getRunMock,
  runEventsMock,
  detectAgentsMock,
  projectBranchesMock,
  updateProjectMock,
  removeProjectMock,
  suggestCommandsMock,
} = vi.hoisted(() => ({
  listProjectsMock: vi.fn(),
  pickFolderMock: vi.fn(),
  addProjectMock: vi.fn(),
  listRunsMock: vi.fn(),
  startRunMock: vi.fn(),
  getRunMock: vi.fn(),
  runEventsMock: vi.fn(),
  detectAgentsMock: vi.fn(),
  projectBranchesMock: vi.fn(),
  updateProjectMock: vi.fn(),
  removeProjectMock: vi.fn(),
  suggestCommandsMock: vi.fn(),
}));

vi.mock('./lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./lib/api')>();
  return {
    ...actual,
    listProjects: listProjectsMock,
    pickFolder: pickFolderMock,
    addProject: addProjectMock,
    listRuns: listRunsMock,
    startRun: startRunMock,
    getRun: getRunMock,
    runEvents: runEventsMock,
    detectAgents: detectAgentsMock,
    projectBranches: projectBranchesMock,
    updateProject: updateProjectMock,
    removeProject: removeProjectMock,
    suggestCommands: suggestCommandsMock,
  };
});

import App from './App.svelte';

beforeEach(() => {
  localStorage.clear();
  localStorage.removeItem('harness-openspec:drafts');
  listProjectsMock.mockReset();
  pickFolderMock.mockReset();
  addProjectMock.mockReset();
  listRunsMock.mockReset();
  startRunMock.mockReset();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  detectAgentsMock.mockReset();
  projectBranchesMock.mockReset();
  updateProjectMock.mockReset();
  removeProjectMock.mockReset();
  suggestCommandsMock.mockReset();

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
});

describe('App', () => {
  it('sin proyectos explica la app y ofrece añadir proyecto', async () => {
    render(App);

    expect(
      await screen.findByRole('heading', {
        name: 'Cambia tus proyectos sin usar la terminal',
      }),
    ).toBeInTheDocument();
    const main = screen.getByRole('main');
    expect(main).toHaveTextContent(/añade un repositorio git/);
    expect(main).toHaveTextContent(/revisas el resultado/);
    expect(
      within(main).getByRole('button', { name: 'Añadir proyecto' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('navigation', { name: 'Navegación principal' }),
    ).toBeInTheDocument();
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
    expect(screen.queryByRole('button', { name: 'Tienda' })).not.toBeInTheDocument();
  });

  it('tras un alta nueva abre el proyecto con la configuración desplegada', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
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
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Tienda' })).toHaveAttribute(
      'aria-current',
      'page',
    );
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
      await screen.findByRole('heading', { name: 'Blog', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
  });

  it('un proyecto repetido abre el existente y no lo duplica', async () => {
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
      screen.queryByRole('button', { name: 'Guardar cambios' }),
    ).not.toBeInTheDocument();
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

    await user.click(screen.getByRole('button', { name: 'Agentes' }));
    expect(
      await screen.findByRole('heading', { name: 'Agentes', level: 1 }),
    ).toBeInTheDocument();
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
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Añade envío gratis',
          phase: { name: 'drafting' },
        }),
        working: true,
      }),
    );
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    const textarea = await screen.findByLabelText('¿Qué quieres cambiar?');
    expect(textarea).toHaveValue('Borrador recuperado');

    await user.clear(textarea);
    await user.type(textarea, 'Añade envío gratis');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    expect(
      await screen.findByRole('heading', { name: 'Ejecución', level: 1 }),
    ).toBeInTheDocument();
    expect(await screen.findByText('Añade envío gratis')).toBeInTheDocument();
    expect(screen.getByText('Trabajando')).toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledWith('r1');
    expect(getRequestDraft(project.id)).toBe('');
  });

  it('al quitar el proyecto desde la configuración vuelve a la vista inicial', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    removeProjectMock.mockResolvedValueOnce(undefined);
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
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
    expect(await screen.findByRole('button', { name: 'Tienda' })).toBeInTheDocument();
  });

  it('desde la ayuda de una ejecución abre la configuración del proyecto', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValue({
      items: [
        makeRunSummary({
          id: 'r1',
          request: 'Ayuda de preparación',
          phase: { name: 'needsHelp' },
          working: false,
        }),
      ],
      warnings: [],
    });
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          project: project.config,
          phase: { name: 'needsHelp' },
          help: {
            reason: 'Falló la preparación.',
            detail: 'npm ci',
            resumePhase: { name: 'preparing' },
          },
        }),
        working: false,
      }),
    );
    render(App);

    await user.click(await screen.findByRole('button', { name: 'Tienda' }));
    await user.click(
      await screen.findByRole('button', { name: /Ayuda de preparación/ }),
    );
    expect(
      await screen.findByText('Se usará la configuración actual del proyecto'),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: /configuración del proyecto/i }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Tienda', level: 1 }),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
  });

  it('mantiene la lista de ejecuciones en la vista del proyecto', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    listRunsMock.mockResolvedValueOnce({
      items: [makeRunSummary({ id: 'r1', request: 'Cambio pendiente' })],
      warnings: [],
    });
    render(App);

    await userEvent.setup().click(
      await screen.findByRole('button', { name: 'Tienda' }),
    );
    expect(await screen.findByText('Cambio pendiente')).toBeInTheDocument();
    const modal = screen.queryByRole('dialog');
    expect(modal).toBeNull();
  });

  it('tras añadir un proyecto nuevo detecta sin guardar y muestra el aviso junto a Empezar', async () => {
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
      checks: [{ name: 'tests', command: 'npm test' }],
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
    expect(suggestCommandsMock).toHaveBeenCalledWith('p1');
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 1'),
    ).toHaveValue('npm test');
    expect(updateProjectMock).not.toHaveBeenCalled();
    expect(
      screen.getByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
  });

  it('no repite la detección al plegar o desplegar la configuración ni al volver al proyecto', async () => {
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

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.queryByRole('button', { name: 'Guardar cambios' }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      await screen.findByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
    await waitFor(() => expect(suggestCommandsMock).toHaveBeenCalledTimes(1));

    await user.click(screen.getByRole('button', { name: 'Agentes' }));
    await screen.findByRole('heading', { name: 'Agentes', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Tienda' }));
    await screen.findByRole('heading', { name: 'Tienda', level: 1 });
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      await screen.findByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
    await waitFor(() => expect(suggestCommandsMock).toHaveBeenCalledTimes(1));
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
  });

  it('un proyecto repetido no lanza la detección', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    listProjectsMock.mockResolvedValueOnce([project]);
    pickFolderMock.mockResolvedValueOnce('/tmp/tienda');
    addProjectMock.mockResolvedValueOnce({ project, existing: true });
    render(App);

    await screen.findByRole('button', { name: 'Tienda' });
    await user.click(screen.getByRole('button', { name: 'Añadir proyecto' }));

    await waitFor(() => expect(addProjectMock).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(
        screen.getByRole('heading', { name: 'Tienda', level: 1 }),
      ).toBeInTheDocument(),
    );
    expect(suggestCommandsMock).not.toHaveBeenCalled();
  });

  it('abrir la configuración desde una ejecución no repite la detección', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    startRunMock.mockResolvedValueOnce('r1');
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          project: project.config,
          request: 'Cambio',
          phase: { name: 'needsHelp' },
          help: {
            reason: 'Falló la preparación.',
            detail: 'npm ci',
            resumePhase: { name: 'preparing' },
          },
        }),
        working: false,
      }),
    );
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

    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Cambio');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    expect(
      await screen.findByText('Se usará la configuración actual del proyecto'),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: /configuración del proyecto/i }),
    );
    expect(
      await screen.findByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
    await waitFor(() => expect(suggestCommandsMock).toHaveBeenCalledTimes(1));
  });
});
