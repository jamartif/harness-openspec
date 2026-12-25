import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { getProjectDraft, setProjectDraft } from './drafts';
import { resetModels } from './models.svelte';
import { defaultModelLists, makeConfig, makeProject } from '../test/fixtures';
import type { CommandSuggestion, DocumentsReport, Project } from './api';

const {
  projectBranchesMock,
  updateProjectMock,
  removeProjectMock,
  suggestCommandsMock,
  listModelsMock,
  pickFolderMock,
  checkDocumentsMock,
} = vi.hoisted(() => ({
  projectBranchesMock: vi.fn(),
  updateProjectMock: vi.fn(),
  removeProjectMock: vi.fn(),
  suggestCommandsMock: vi.fn(),
  listModelsMock: vi.fn(),
  pickFolderMock: vi.fn(),
  checkDocumentsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    projectBranches: projectBranchesMock,
    updateProject: updateProjectMock,
    removeProject: removeProjectMock,
    suggestCommands: suggestCommandsMock,
    listModels: listModelsMock,
    pickFolder: pickFolderMock,
    checkDocuments: checkDocumentsMock,
  };
});

import ProjectSettings from './ProjectSettings.svelte';

beforeEach(() => {
  localStorage.clear();
  projectBranchesMock.mockReset();
  updateProjectMock.mockReset();
  removeProjectMock.mockReset();
  suggestCommandsMock.mockReset();
  listModelsMock.mockReset();
  pickFolderMock.mockReset();
  checkDocumentsMock.mockReset();
  resetModels();
  projectBranchesMock.mockResolvedValue({
    branches: ['main', 'dev'],
    current: 'main',
  });
  suggestCommandsMock.mockResolvedValue({ setup: [], checks: [] });
  listModelsMock.mockResolvedValue(defaultModelLists());
  pickFolderMock.mockResolvedValue(null);
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function renderSettings(
  project: Project = makeProject(),
  extra: {
    onSaved?: (p: Project) => void;
    onRemoved?: (id: string) => void;
    onBack?: () => void;
    detectOnOpen?: boolean;
    onDetectOnOpenConsumed?: () => void;
    onConfigDirtyChange?: (dirty: boolean) => void;
  } = {},
) {
  const result = render(ProjectSettings, { project, ...extra });
  await waitFor(() =>
    expect(screen.queryByText('Cargando ramas…')).not.toBeInTheDocument(),
  );
  await waitFor(() =>
    expect(screen.queryAllByText('Buscando modelos…')).toHaveLength(0),
  );
  return result;
}

describe('ProjectSettings', () => {
  it('muestra los campos, el repositorio solo lectura, las ramas y los avisos de riesgo', async () => {
    const project = makeProject({
      name: 'Tienda',
      config: makeConfig({
        repo: '/tmp/tienda',
        baseBranch: 'main',
        checkTimeoutSecs: 900,
      }),
    });

    await renderSettings(project);

    expect(screen.getByLabelText('Nombre')).toHaveValue('Tienda');
    const repo = screen.getByLabelText('Repositorio');
    expect(repo).toHaveValue('/tmp/tienda');
    expect(repo).toHaveAttribute('readonly');

    const branch = screen.getByLabelText('Rama de partida');
    expect(branch).toHaveValue('main');
    expect(
      within(branch).getByRole('option', { name: 'dev' }),
    ).toBeInTheDocument();
    expect(
      within(branch).getByRole('option', { name: 'main' }),
    ).toBeInTheDocument();

    expect(screen.getByLabelText('Límite de cada comprobación (minutos)')).toHaveValue(
      15,
    );
    expect(
      screen.getByText(/Las comprobaciones ejecutan código escrito por agentes/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /El código del proyecto se envía a los proveedores de los modelos elegidos/,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Este proyecto no tiene comprobaciones: los cambios no se verificarán/),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('CLI para redactar')).toHaveValue('claude');
    expect(screen.getByLabelText('Modelo para redactar')).toHaveValue(
      'claude-opus-5-6',
    );
    expect(screen.getByLabelText('Modelo para implementar')).toHaveValue(
      'opencode-go/deepseek-v4.1-flash',
    );
    expect(screen.getByText('CLI para redactar')).toHaveClass(
      'visually-hidden',
    );
    expect(screen.getByText('Modelo para redactar')).toHaveClass(
      'visually-hidden',
    );
    expect(listModelsMock).toHaveBeenCalledTimes(1);
  });

  it('cambia de CLI sin elegir por su cuenta y recuerda lo elegido por CLI', async () => {
    const user = userEvent.setup();
    await renderSettings(makeProject());

    const cli = screen.getByLabelText('CLI para redactar');
    const model = screen.getByLabelText('Modelo para redactar');
    expect(cli).toHaveValue('claude');
    expect(model).toHaveValue('claude-opus-5-6');

    await user.selectOptions(cli, 'opencode');
    expect(model).toHaveValue('');
    expect(
      within(model).getByRole('option', { name: 'Elige un modelo' }),
    ).toBeInTheDocument();

    await user.selectOptions(model, 'opencode-go/glm-5');
    await user.selectOptions(cli, 'codex');
    expect(model).toHaveValue('');
    await user.selectOptions(model, 'gpt-5.2-codex');
    await user.selectOptions(cli, 'copilot');
    expect(model).toHaveValue('');
    await user.selectOptions(model, 'auto');

    await user.selectOptions(cli, 'codex');
    expect(model).toHaveValue('gpt-5.2-codex');
    await user.selectOptions(cli, 'copilot');
    expect(model).toHaveValue('auto');
    await user.selectOptions(cli, 'opencode');
    expect(model).toHaveValue('opencode-go/glm-5');
    await user.selectOptions(cli, 'claude');
    expect(model).toHaveValue('claude-opus-5-6');

    const implementerCli = screen.getByLabelText('CLI para implementar');
    const implementerModel = screen.getByLabelText('Modelo para implementar');
    expect(implementerCli).toHaveValue('opencode');
    await user.selectOptions(implementerCli, 'claude');
    expect(implementerModel).toHaveValue('');
    expect(listModelsMock).toHaveBeenCalledTimes(1);
  });

  it('mantiene visible la rama guardada aunque ya no exista y avisa', async () => {
    const project = makeProject({
      config: makeConfig({ baseBranch: 'antigua' }),
    });

    await renderSettings(project);

    const branch = screen.getByLabelText('Rama de partida');
    expect(branch).toHaveValue('antigua');
    expect(
      within(branch).getByRole('option', { name: 'antigua' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText('La rama guardada ya no está en el repositorio.'),
    ).toBeInTheDocument();
  });

  it('muestra el error al leer las ramas y conserva la guardada', async () => {
    projectBranchesMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer las ramas.',
    });
    const project = makeProject({
      config: makeConfig({ baseBranch: 'main' }),
    });

    render(ProjectSettings, { project });

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudieron leer las ramas.',
    );
    const branch = screen.getByLabelText('Rama de partida');
    expect(branch).toHaveValue('main');
    expect(
      within(branch).getByRole('option', { name: 'main' }),
    ).toBeInTheDocument();
  });

  it('añade y quita comandos de preparación y comprobaciones', async () => {
    const user = userEvent.setup();
    await renderSettings();

    await user.click(
      screen.getByRole('button', { name: 'Añadir comando de preparación' }),
    );
    const setup = screen.getByLabelText('Comando de preparación 1');
    await user.type(setup, 'npm ci');
    expect(setup).toHaveValue('npm ci');

    await user.click(screen.getByRole('button', { name: 'Añadir comprobación' }));
    const checkName = screen.getByLabelText('Nombre de la comprobación 1');
    const checkCommand = screen.getByLabelText(
      'Comando de la comprobación 1',
    );
    await user.type(checkName, 'tests');
    await user.type(checkCommand, 'npm test');

    await user.click(screen.getByRole('button', { name: 'Añadir comprobación' }));
    await user.type(
      screen.getByLabelText('Nombre de la comprobación 2'),
      'lint',
    );
    await user.click(
      screen.getByRole('button', { name: 'Quitar comprobación 1' }),
    );

    expect(
      screen.queryByLabelText('Nombre de la comprobación 2'),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText('Nombre de la comprobación 1')).toHaveValue(
      'lint',
    );
    expect(
      screen.queryByText(/los cambios no se verificarán/),
    ).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Quitar comando de preparación 1' }),
    );
    expect(
      screen.queryByLabelText('Comando de preparación 1'),
    ).not.toBeInTheDocument();
  });

  it('guarda todos los campos, convierte minutos a segundos y avisa de cambios sin guardar', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        repo: '/tmp/tienda',
        baseBranch: 'main',
        checkTimeoutSecs: 1800,
      }),
    });
    const onSaved = vi.fn();
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project, { onSaved });

    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();

    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Tienda nueva');
    await user.selectOptions(
      screen.getByLabelText('Rama de partida'),
      'dev',
    );
    await user.click(
      screen.getByRole('button', { name: 'Añadir comando de preparación' }),
    );
    await user.type(screen.getByLabelText('Comando de preparación 1'), 'npm ci');
    await user.click(screen.getByRole('button', { name: 'Añadir comprobación' }));
    await user.type(
      screen.getByLabelText('Nombre de la comprobación 1'),
      'tests',
    );
    await user.type(
      screen.getByLabelText('Comando de la comprobación 1'),
      'npm test',
    );
    const timeout = screen.getByLabelText(
      'Límite de cada comprobación (minutos)',
    );
    await user.clear(timeout);
    await user.type(timeout, '15');
    await user.selectOptions(screen.getByLabelText('CLI para redactar'), 'opencode');
    const drafterModel = screen.getByLabelText('Modelo para redactar');
    expect(drafterModel).toHaveValue('');
    await user.selectOptions(drafterModel, 'opencode-go/glm-5');

    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock).toHaveBeenCalledWith({
      id: project.id,
      name: 'Tienda nueva',
      config: {
        repo: '/tmp/tienda',
        baseBranch: 'dev',
        setup: ['npm ci'],
        checks: [{ name: 'tests', command: 'npm test' }],
        checkTimeoutSecs: 900,
        documents: [],
        documentExclusions: [],
        tokenLimit: null,
      },
      models: {
        drafter: { cli: 'opencode', model: 'opencode-go/glm-5' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: {
          cli: 'opencode',
          model: 'opencode-go/deepseek-v4.1-flash',
        },
        escalation: null,
      },
    });
    expect(onSaved).toHaveBeenCalledWith(updateProjectMock.mock.calls[0][0]);
    expect(await screen.findByText('Cambios guardados.')).toBeInTheDocument();
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toBe('');
  });

  it('conserva lo editado al recargar los datos en segundo plano y tras remontar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ name: 'Original' });
    const view = await renderSettings(project);

    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Borrador local');

    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();

    const remote = makeProject({ name: 'Actualizado en segundo plano' });
    await view.rerender({ project: remote });

    expect(screen.getByLabelText('Nombre')).toHaveValue('Borrador local');
    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toContain('Borrador local');

    view.unmount();
    render(ProjectSettings, { project: remote });
    await waitFor(() =>
      expect(screen.queryByText('Cargando ramas…')).not.toBeInTheDocument(),
    );
    expect(screen.getByLabelText('Nombre')).toHaveValue('Borrador local');
    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();
  });

  it('actualiza el formulario ajeno cuando no hay cambios locales', async () => {
    const project = makeProject({ name: 'Original' });
    const view = await renderSettings(project);

    await view.rerender({ project: makeProject({ name: 'Remoto' }) });
    expect(screen.getByLabelText('Nombre')).toHaveValue('Remoto');
  });

  it('recupera un borrador guardado con Codex y GitHub Copilot', async () => {
    const project = makeProject({ id: 'p1', name: 'Proyecto' });
    const draft = {
      name: 'Borrador con Codex y Copilot',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      models: {
        drafter: { cli: 'codex', model: 'gpt-5.2-codex' },
        reviewer: { cli: 'copilot', model: 'auto' },
        implementer: { cli: 'claude', model: 'claude-opus-5-6' },
      },
    };
    setProjectDraft(project.id, 'config', JSON.stringify(draft));

    await renderSettings(project);

    expect(screen.getByLabelText('Nombre')).toHaveValue(
      'Borrador con Codex y Copilot',
    );
    expect(screen.getByLabelText('CLI para redactar')).toHaveValue('codex');
    expect(screen.getByLabelText('Modelo para redactar')).toHaveValue(
      'gpt-5.2-codex',
    );
    expect(screen.getByLabelText('CLI para revisar')).toHaveValue('copilot');
    expect(screen.getByLabelText('Modelo para revisar')).toHaveValue('auto');
    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();
  });

  it('ignora un borrador de configuración dañado', async () => {
    const project = makeProject({ name: 'Proyecto' });
    setProjectDraft(project.id, 'config', '{roto');

    await renderSettings(project);

    expect(screen.getByLabelText('Nombre')).toHaveValue('Proyecto');
    expect(getProjectDraft(project.id, 'config')).toBe('');
  });

  it('muestra los errores de campos junto a su campo, asociados y con foco en el primero', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        setup: ['npm ci'],
        checks: [{ name: 'tests', command: 'npm test' }],
      }),
      models: {
        drafter: { cli: 'claude', model: '' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: { cli: 'opencode', model: '' },
      },
    });
    updateProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos marcados.',
      fields: {
        name: 'Escribe un nombre.',
        'setup.0': 'El comando de preparación no puede estar vacío.',
        'checks.0.command': 'Escribe el comando de la comprobación.',
        'models.drafter': 'Escribe un modelo.',
        checkTimeoutSecs: 'El límite debe estar entre 10 segundos y 4 horas.',
      },
    });

    await renderSettings(project);
    await user.type(screen.getByLabelText('Nombre'), 'x');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    expect(await screen.findByText('Revisa los campos marcados.')).toBeInTheDocument();

    const name = screen.getByLabelText('Nombre');
    const nameError = screen.getByText('Escribe un nombre.');
    expect(name).toHaveAttribute('aria-invalid', 'true');
    expect(name).toHaveAttribute('aria-describedby', nameError.id);
    expect(nameError.id).not.toBe('');

    const setup = screen.getByLabelText('Comando de preparación 1');
    const setupError = screen.getByText(
      'El comando de preparación no puede estar vacío.',
    );
    expect(setup).toHaveAttribute('aria-describedby', setupError.id);

    const command = screen.getByLabelText('Comando de la comprobación 1');
    const commandError = screen.getByText(
      'Escribe el comando de la comprobación.',
    );
    expect(command).toHaveAttribute('aria-describedby', commandError.id);

    const model = screen.getByLabelText('Modelo para redactar');
    const modelError = screen.getByText('Escribe un modelo.');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', modelError.id);
    expect(modelError.closest('.field')).toBe(model.closest('.field'));

    const timeout = screen.getByLabelText(
      'Límite de cada comprobación (minutos)',
    );
    const timeoutError = screen.getByText(
      'El límite debe estar entre 10 segundos y 4 horas.',
    );
    expect(timeout).toHaveAttribute('aria-describedby', timeoutError.id);

    await waitFor(() => expect(name).toHaveFocus());
  });

  it('enfoca el primer error aunque no sea el nombre', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        checks: [{ name: '', command: '' }],
      }),
    });
    updateProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos marcados.',
      fields: {
        'checks.0.command': 'Falta el comando.',
        'models.implementer': 'Falta el modelo.',
      },
    });

    await renderSettings(project);
    await user.type(screen.getByLabelText('Nombre'), 'x');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    const command = screen.getByLabelText('Comando de la comprobación 1');
    await waitFor(() => expect(command).toHaveFocus());
  });

  it('pide confirmación en un diálogo para quitar el proyecto sin borrar repositorio ni ejecuciones', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    const onRemoved = vi.fn();
    removeProjectMock.mockResolvedValueOnce(undefined);

    await renderSettings(project, { onRemoved });

    await user.click(screen.getByRole('button', { name: 'Quitar proyecto' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent(
      'No se borra tu repositorio ni las ejecuciones guardadas.',
    );
    expect(dialog).toHaveAttribute('open');

    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(removeProjectMock).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Quitar proyecto' }));
    const secondDialog = await screen.findByRole('dialog');
    await user.click(within(secondDialog).getByRole('button', { name: 'Quitar' }));

    await waitFor(() => expect(removeProjectMock).toHaveBeenCalledWith(project.id));
    expect(onRemoved).toHaveBeenCalledWith(project.id);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('explica el rechazo al quitar un proyecto con una ejecución en marcha', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    const onRemoved = vi.fn();
    removeProjectMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Pausa la ejecución en marcha antes de quitar el proyecto.',
    });

    await renderSettings(project, { onRemoved });
    await user.click(screen.getByRole('button', { name: 'Quitar proyecto' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: 'Quitar' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'Pausa la ejecución en marcha antes de quitar el proyecto.',
    );
    expect(onRemoved).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('al abrir tras un alta detecta, rellena sin guardar, avisa y consume la señal', async () => {
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });
    const onConsumed = vi.fn();
    const onConfigDirtyChange = vi.fn();

    render(ProjectSettings, {
      project,
      detectOnOpen: true,
      onDetectOnOpenConsumed: onConsumed,
      onConfigDirtyChange,
    });

    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(suggestCommandsMock).toHaveBeenCalledWith('p1');
    expect(onConsumed).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(screen.getByLabelText('Nombre de la comprobación 1')).toHaveValue(
      'tests',
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 1'),
    ).toHaveValue('npm test');
    expect(updateProjectMock).not.toHaveBeenCalled();
    expect(getProjectDraft('p1', 'config')).toContain('npm ci');
    expect(onConfigDirtyChange).toHaveBeenLastCalledWith(true);
  });

  it('no repite la detección automática mientras la señal siga activa', async () => {
    const project = makeProject({ id: 'p1' });
    const onConsumed = vi.fn();
    suggestCommandsMock.mockResolvedValue({
      setup: ['npm ci'],
      checks: [],
    });

    const view = render(ProjectSettings, {
      project,
      detectOnOpen: true,
      onDetectOnOpenConsumed: onConsumed,
    });
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();

    await view.rerender({
      project,
      detectOnOpen: true,
      onDetectOnOpenConsumed: onConsumed,
    });
    await act(async () => {
      await Promise.resolve();
    });

    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);
    expect(onConsumed).toHaveBeenCalledTimes(1);
    expect(screen.getAllByLabelText(/Comando de preparación/)).toHaveLength(1);
  });

  it('si la propuesta viene vacía lo explica aunque no haya comandos', async () => {
    const project = makeProject();
    suggestCommandsMock.mockResolvedValueOnce({ setup: [], checks: [] });

    await renderSettings(project);
    await userEvent
      .setup()
      .click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(
      await screen.findByText(
        'No se han reconocido comandos. Añádelos para que los cambios se verifiquen.',
      ),
    ).toBeInTheDocument();
    expect(updateProjectMock).not.toHaveBeenCalled();
  });

  it('el botón añade solo lo que falta sin tocar lo escrito y lo guarda como borrador', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        setup: ['npm ci'],
        checks: [{ name: 'lint', command: 'npm run lint' }],
      }),
    });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: ['npm ci', 'npm install'],
      checks: [
        { name: 'lint', command: 'npm run lint' },
        { name: 'tests', command: 'npm test' },
      ],
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(screen.getByLabelText('Comando de preparación 2')).toHaveValue(
      'npm install',
    );
    expect(screen.getByLabelText('Nombre de la comprobación 1')).toHaveValue(
      'lint',
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 1'),
    ).toHaveValue('npm run lint');
    expect(screen.getByLabelText('Nombre de la comprobación 2')).toHaveValue(
      'tests',
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 2'),
    ).toHaveValue('npm test');
    expect(updateProjectMock).not.toHaveBeenCalled();
    expect(getProjectDraft(project.id, 'config')).toContain('npm install');
    expect(
      screen.getByText('Hay cambios sin guardar'),
    ).toBeInTheDocument();
  });

  it('si ya estaban todos avisa de que no hay comandos nuevos', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        setup: ['npm ci'],
        checks: [{ name: 'tests', command: 'npm test' }],
      }),
    });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: [' npm ci '],
      checks: [{ name: 'tests', command: 'npm test' }],
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(await screen.findByText('No hay comandos nuevos.')).toBeInTheDocument();
    expect(screen.getAllByLabelText(/Comando de preparación/)).toHaveLength(1);
    expect(screen.getAllByLabelText(/Nombre de la comprobación/)).toHaveLength(1);
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
  });

  it('renombra una comprobación si el nombre ya existe con otro comando', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        checks: [{ name: 'tests', command: 'cargo test' }],
      }),
    });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: [],
      checks: [{ name: 'tests', command: 'npm test' }],
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(
      await screen.findByLabelText('Nombre de la comprobación 2'),
    ).toHaveValue('tests 2');
    expect(
      screen.getByLabelText('Comando de la comprobación 2'),
    ).toHaveValue('npm test');
  });

  it('deshabilita el botón con «Detectando…» mientras se detecta y no lanza dos peticiones', async () => {
    const user = userEvent.setup();
    const pending = deferred<CommandSuggestion>();
    suggestCommandsMock.mockReturnValueOnce(pending.promise);
    const project = makeProject();

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));

    const busy = screen.getByRole('button', { name: 'Detectando…' });
    expect(busy).toBeDisabled();
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);
    await user.click(busy);
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);

    await act(async () => {
      pending.resolve({
        setup: ['npm ci'],
        checks: [{ name: 'tests', command: 'npm test' }],
      });
      await Promise.resolve();
    });

    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Detectar comandos' })).toBeEnabled();
  });

  it('dos detecciones seguidas no duplican los comandos', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    suggestCommandsMock.mockResolvedValue({
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));
    expect(await screen.findByText('No hay comandos nuevos.')).toBeInTheDocument();
    expect(screen.getAllByLabelText(/Comando de preparación/)).toHaveLength(1);
    expect(screen.getAllByLabelText(/Nombre de la comprobación/)).toHaveLength(1);
  });

  it('muestra el error de detección junto al botón y deja configurar a mano', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    suggestCommandsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer los manifiestos.',
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudieron leer los manifiestos.',
    );
    await user.click(screen.getByRole('button', { name: 'Añadir comprobación' }));
    await user.type(screen.getByLabelText('Nombre de la comprobación 1'), 'manual');
    await user.type(
      screen.getByLabelText('Comando de la comprobación 1'),
      'npm test',
    );
    expect(screen.getByLabelText('Nombre de la comprobación 1')).toHaveValue(
      'manual',
    );
  });

  it('descarta la respuesta tardía de otro proyecto', async () => {
    const user = userEvent.setup();
    const pending = deferred<CommandSuggestion>();
    suggestCommandsMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({ id: 'p1', name: 'Uno' });
    const second = makeProject({ id: 'p2', name: 'Dos' });
    const view = await renderSettings(first);

    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));
    await view.rerender({ project: second });
    await act(async () => {
      pending.resolve({
        setup: ['npm ci'],
        checks: [{ name: 'tests', command: 'npm test' }],
      });
      await Promise.resolve();
    });

    expect(screen.getByLabelText('Nombre')).toHaveValue('Dos');
    expect(
      screen.queryByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText('Comando de preparación 1'),
    ).not.toBeInTheDocument();
    expect(getProjectDraft('p2', 'config')).toBe('');
  });

  it('todo lo detectado se muestra como texto, sin interpretar HTML', async () => {
    const project = makeProject();
    const setup = 'echo "<script>alert(1)</script>"';
    const name = '<b>tests</b>';
    const command = 'npm test && echo <img src=x onerror=alert(1)>';
    suggestCommandsMock.mockResolvedValueOnce({
      setup: [setup],
      checks: [{ name, command }],
    });

    await renderSettings(project);
    await userEvent
      .setup()
      .click(screen.getByRole('button', { name: 'Detectar comandos' }));

    expect(
      await screen.findByLabelText('Comando de preparación 1'),
    ).toHaveValue(setup);
    expect(screen.getByLabelText('Nombre de la comprobación 1')).toHaveValue(
      name,
    );
    expect(
      screen.getByLabelText('Comando de la comprobación 1'),
    ).toHaveValue(command);
    expect(document.querySelector('script')).toBeNull();
    expect(document.querySelector('img')).toBeNull();
  });

  it('avisa de los cambios sin guardar al editar y al guardar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Original' });
    const onConfigDirtyChange = vi.fn();
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project, { onConfigDirtyChange });
    expect(onConfigDirtyChange).toHaveBeenLastCalledWith(false);

    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Nuevo');
    expect(onConfigDirtyChange).toHaveBeenLastCalledWith(true);

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() =>
      expect(onConfigDirtyChange).toHaveBeenLastCalledWith(false),
    );
  });
  it('muestra las secciones con sus avisos de riesgo y el botón de volver', async () => {
    const user = userEvent.setup();
    const onBack = vi.fn();
    const project = makeProject({ name: 'Tienda' });
    await renderSettings(project, { onBack });

    for (const name of [
      'Proyecto',
      'Preparación',
      'Comprobaciones',
      'Documentos',
      'Modelos',
      'Quitar proyecto',
    ]) {
      expect(
        screen.getByRole('heading', { name, level: 2 }),
      ).toBeInTheDocument();
    }
    expect(
      screen.getByText(/Las comprobaciones ejecutan código escrito por agentes/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /El código del proyecto se envía a los proveedores de los modelos elegidos/,
      ),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Volver a Tienda' }),
    );
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it('solo muestra la barra de guardar con cambios y Descartar cambios restaura el borrador', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Original' });
    await renderSettings(project);

    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Descartar cambios' }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Guardar' })).not.toBeInTheDocument();

    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Nuevo');

    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Descartar cambios' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Guardar' })).toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toContain('Nuevo');

    await user.click(
      screen.getByRole('button', { name: 'Descartar cambios' }),
    );

    expect(screen.getByLabelText('Nombre')).toHaveValue('Original');
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Guardar' })).not.toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toBe('');
  });

  it('conserva el borrador al salir con Volver sin guardar', async () => {
    const user = userEvent.setup();
    const onBack = vi.fn();
    const project = makeProject({ id: 'p1', name: 'Original' });
    const view = await renderSettings(project, { onBack });

    const setupButton = screen.getByRole('button', {
      name: 'Añadir comando de preparación',
    });
    await user.click(setupButton);
    await user.type(
      screen.getByLabelText('Comando de preparación 1'),
      'npm ci',
    );

    await user.click(
      screen.getByRole('button', { name: 'Volver a Original' }),
    );
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(getProjectDraft(project.id, 'config')).toContain('npm ci');

    view.unmount();
    await renderSettings(project);
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
  });
  it('con detectOnOpen apagado no lanza la detección automática', async () => {
    await renderSettings(makeProject());
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(suggestCommandsMock).not.toHaveBeenCalled();
  });

  it('muestra la sección de documentos entre comprobaciones y modelos y solo comprueba si hay carpetas', async () => {
    await renderSettings(makeProject());

    const headings = screen
      .getAllByRole('heading', { level: 2 })
      .map((heading) => heading.textContent);
    expect(headings.indexOf('Documentos')).toBeGreaterThan(
      headings.indexOf('Comprobaciones'),
    );
    expect(headings.indexOf('Documentos')).toBeLessThan(
      headings.indexOf('Modelos'),
    );
    expect(
      screen.getByText(
        /La app busca aquí antes de redactar\. Los originales no se modifican\./,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Solo afecta a esta búsqueda: si la carpeta está en el repositorio, los agentes pueden leerla/,
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Comprobar documentos' }),
    ).not.toBeInTheDocument();
  });

  it('añade carpetas, ignora repetidas y cancelación, y las quita', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Original' });
    await renderSettings(project);

    pickFolderMock.mockResolvedValueOnce(null);
    await user.click(screen.getByRole('button', { name: 'Añadir carpeta' }));
    await waitFor(() => expect(pickFolderMock).toHaveBeenCalledTimes(1));
    expect(
      screen.queryByLabelText('Carpeta de documentos 1'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toBe('');

    pickFolderMock.mockResolvedValueOnce('/tmp/docs');
    await user.click(screen.getByRole('button', { name: 'Añadir carpeta' }));
    expect(
      await screen.findByLabelText('Carpeta de documentos 1'),
    ).toHaveValue('/tmp/docs');
    expect(screen.getByLabelText('Carpeta de documentos 1')).toHaveAttribute(
      'readonly',
    );
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();

    pickFolderMock.mockResolvedValueOnce('/tmp/docs');
    await user.click(screen.getByRole('button', { name: 'Añadir carpeta' }));
    await waitFor(() => expect(pickFolderMock).toHaveBeenCalledTimes(3));
    expect(screen.getAllByLabelText(/Carpeta de documentos/)).toHaveLength(1);

    await user.click(screen.getByRole('button', { name: 'Quitar carpeta 1' }));
    expect(
      screen.queryByLabelText('Carpeta de documentos 1'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
    expect(getProjectDraft(project.id, 'config')).toBe('');
  });

  it('añade, edita y quita exclusiones', async () => {
    const user = userEvent.setup();
    await renderSettings(makeProject());

    await user.click(screen.getByRole('button', { name: 'Añadir exclusión' }));
    await user.type(screen.getByLabelText('Exclusión 1'), 'privado');
    await user.click(screen.getByRole('button', { name: 'Añadir exclusión' }));
    await user.type(screen.getByLabelText('Exclusión 2'), 'borradores');
    expect(screen.getByLabelText('Exclusión 1')).toHaveValue('privado');
    expect(screen.getByLabelText('Exclusión 2')).toHaveValue('borradores');

    await user.click(
      screen.getByRole('button', { name: 'Quitar exclusión 1' }),
    );
    expect(
      screen.queryByLabelText('Exclusión 2'),
    ).not.toBeInTheDocument();
    expect(screen.getByLabelText('Exclusión 1')).toHaveValue('borradores');

    await user.click(
      screen.getByRole('button', { name: 'Quitar exclusión 1' }),
    );
    expect(
      screen.queryByLabelText('Exclusión 1'),
    ).not.toBeInTheDocument();
  });

  it('guarda carpetas y exclusiones de documentos', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      config: makeConfig({
        documents: ['/tmp/docs'],
        documentExclusions: ['privado'],
      }),
    });
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Añadir exclusión' }));
    await user.type(screen.getByLabelText('Exclusión 2'), 'temporal');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].config).toEqual({
      repo: '/tmp/proyecto',
      baseBranch: 'main',
      setup: [],
      checks: [],
      checkTimeoutSecs: 1800,
      documents: ['/tmp/docs'],
      documentExclusions: ['privado', 'temporal'],
      tokenLimit: null,
    });
  });

  it('comprueba documentos, muestra todos los motivos y exclusiones sin coincidencia, y borra el resultado al cambiar las listas', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        documents: ['/tmp/docs'],
        documentExclusions: ['privado'],
      }),
    });
    const unreadable: DocumentsReport['unreadable'] = [
      { path: 'falta', reason: 'missingFolder' },
      { path: 'sin-permiso', reason: 'denied' },
      { path: 'escaneado.pdf', reason: 'scanned' },
      { path: 'cerrado.pdf', reason: 'locked' },
      { path: 'roto.docx', reason: 'damaged' },
      { path: 'grande.pdf', reason: 'tooBig' },
      { path: 'lento.pdf', reason: 'timeout' },
      { path: 'muchos', reason: 'limit' },
    ];
    checkDocumentsMock.mockResolvedValue({
      files: 3,
      unreadable,
      unmatchedExclusions: ['privado'],
    });

    await renderSettings(project);
    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );

    expect(await screen.findByText('3 documentos legibles.')).toBeInTheDocument();
    expect(checkDocumentsMock).toHaveBeenCalledWith(['/tmp/docs'], ['privado']);
    for (const reason of [
      'no se encuentra la carpeta',
      'no hay permiso para leerlo',
      'sin texto; parece escaneado',
      'protegido con contraseña',
      'no se puede abrir',
      'ocupa más de 20 MB',
      'ha tardado demasiado',
      'demasiados archivos; solo se han leído los primeros 2000',
    ]) {
      expect(
        screen.getByText(
          (_, element) =>
            element?.tagName === 'LI' &&
            (element.textContent ?? '').includes(reason),
        ),
      ).toBeInTheDocument();
    }
    expect(
      screen.getByText('“privado” no coincide con nada en estas carpetas.'),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText('Exclusión 1'), 'x');
    expect(
      screen.queryByText('3 documentos legibles.'),
    ).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );
    expect(await screen.findByText('3 documentos legibles.')).toBeInTheDocument();

    pickFolderMock.mockResolvedValueOnce('/tmp/more');
    await user.click(screen.getByRole('button', { name: 'Añadir carpeta' }));
    expect(
      await screen.findByLabelText('Carpeta de documentos 2'),
    ).toHaveValue('/tmp/more');
    expect(
      screen.queryByText('3 documentos legibles.'),
    ).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );
    expect(await screen.findByText('3 documentos legibles.')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Quitar carpeta 2' }));
    expect(
      screen.queryByText('3 documentos legibles.'),
    ).not.toBeInTheDocument();
  });

  it('muestra un documento legible en singular', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({ documents: ['/tmp/docs'] }),
    });
    checkDocumentsMock.mockResolvedValueOnce({
      files: 1,
      unreadable: [],
      unmatchedExclusions: [],
    });

    await renderSettings(project);
    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );

    expect(await screen.findByText('1 documento legible.')).toBeInTheDocument();
  });

  it('deshabilita el botón con «Comprobando…» mientras comprueba y no lanza dos peticiones', async () => {
    const user = userEvent.setup();
    const pending = deferred<DocumentsReport>();
    checkDocumentsMock.mockReturnValueOnce(pending.promise);
    const project = makeProject({
      config: makeConfig({ documents: ['/tmp/docs'] }),
    });

    await renderSettings(project);
    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );

    const busy = screen.getByRole('button', { name: 'Comprobando…' });
    expect(busy).toBeDisabled();
    expect(checkDocumentsMock).toHaveBeenCalledTimes(1);
    await user.click(busy);
    expect(checkDocumentsMock).toHaveBeenCalledTimes(1);

    await act(async () => {
      pending.resolve({
        files: 2,
        unreadable: [],
        unmatchedExclusions: [],
      });
      await Promise.resolve();
    });

    expect(await screen.findByText('2 documentos legibles.')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    ).toBeEnabled();
  });

  it('muestra el error de comprobar documentos y permite reintentar', async () => {
    const user = userEvent.setup();
    checkDocumentsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron comprobar los documentos.',
    });
    const project = makeProject({
      config: makeConfig({ documents: ['/tmp/docs'] }),
    });

    await renderSettings(project);
    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudieron comprobar los documentos.',
    );
    expect(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    ).toBeEnabled();
  });

  it('marca la exclusión no válida al comprobar los documentos', async () => {
    const user = userEvent.setup();
    checkDocumentsMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos marcados.',
      fields: {
        'documentExclusions.0':
          'Escribe una ruta relativa a la carpeta de documentos.',
      },
    });
    await renderSettings(
      makeProject({
        config: makeConfig({
          documents: ['/tmp/docs'],
          documentExclusions: ['../fuera'],
        }),
      }),
    );
    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );

    expect(
      await screen.findByText(
        'Escribe una ruta relativa a la carpeta de documentos.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Exclusión 1')).toHaveAttribute(
      'aria-invalid',
      'true',
    );
  });

  it('descarta la respuesta tardía de comprobar documentos de otro proyecto', async () => {
    const user = userEvent.setup();
    const pending = deferred<DocumentsReport>();
    checkDocumentsMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({
      id: 'p1',
      name: 'Uno',
      config: makeConfig({ documents: ['/tmp/uno'] }),
    });
    const second = makeProject({ id: 'p2', name: 'Dos' });
    const view = await renderSettings(first);

    await user.click(
      screen.getByRole('button', { name: 'Comprobar documentos' }),
    );
    await view.rerender({ project: second });
    await act(async () => {
      pending.resolve({
        files: 1,
        unreadable: [],
        unmatchedExclusions: [],
      });
      await Promise.resolve();
    });

    expect(screen.getByLabelText('Nombre')).toHaveValue('Dos');
    expect(
      screen.queryByText('1 documento legible.'),
    ).not.toBeInTheDocument();
    expect(getProjectDraft('p2', 'config')).toBe('');
  });

  it('muestra los errores de carpetas y exclusiones junto a su campo y enfoca el primero', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        documents: ['/tmp/no-existe'],
        documentExclusions: ['../fuera'],
      }),
    });
    updateProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos marcados.',
      fields: {
        'documents.0': 'La carpeta no existe.',
        'documentExclusions.0':
          'Escribe una ruta relativa a la carpeta de documentos.',
        'models.drafter': 'Escribe un modelo.',
      },
    });

    await renderSettings(project);
    await user.type(screen.getByLabelText('Nombre'), 'x');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    const folder = screen.getByLabelText('Carpeta de documentos 1');
    const folderError = await screen.findByText('La carpeta no existe.');
    expect(folder).toHaveAttribute('aria-invalid', 'true');
    expect(folder).toHaveAttribute('aria-describedby', folderError.id);

    const exclusion = screen.getByLabelText('Exclusión 1');
    const exclusionError = screen.getByText(
      'Escribe una ruta relativa a la carpeta de documentos.',
    );
    expect(exclusion).toHaveAttribute('aria-invalid', 'true');
    expect(exclusion).toHaveAttribute('aria-describedby', exclusionError.id);

    await waitFor(() => expect(folder).toHaveFocus());
  });

  it('lee un borrador antiguo sin campos de documentos y permite guardar con listas vacías', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Proyecto' });
    const draft = {
      name: 'Borrador antiguo',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      models: {
        drafter: { cli: 'claude', model: 'claude-opus-5-6' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: {
          cli: 'opencode',
          model: 'opencode-go/deepseek-v4.1-flash',
        },
      },
    };
    setProjectDraft(project.id, 'config', JSON.stringify(draft));
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project);

    expect(screen.getByLabelText('Nombre')).toHaveValue('Borrador antiguo');
    expect(
      screen.queryByLabelText(/Carpeta de documentos/),
    ).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/Exclusión/)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].config.documents).toEqual([]);
    expect(
      updateProjectMock.mock.calls[0][0].config.documentExclusions,
    ).toEqual([]);
  });
});

describe('ProjectSettings: refuerzo y límite de tokens', () => {
  const refuerzo = () =>
    screen.getByRole('checkbox', { name: 'Usar un modelo de refuerzo' });
  const limite = () =>
    screen.getByRole('checkbox', {
      name: 'Parar al llegar a un número de tokens',
    });
  const save = () => screen.getByRole('button', { name: 'Guardar' });

  it('al marcar el refuerzo propone la CLI del que implementa y al desmarcarlo guarda null', async () => {
    const user = userEvent.setup();
    updateProjectMock.mockImplementation(async (p: Project) => p);
    await renderSettings(
      makeProject({
        models: {
          ...makeProject().models,
          escalation: { cli: 'claude', model: 'claude-opus-5-6' },
        },
      }),
    );

    expect(refuerzo()).toBeChecked();
    await user.click(refuerzo());
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
    await user.click(save());
    expect(updateProjectMock.mock.calls[0][0].models.escalation).toBeNull();

    await user.click(refuerzo());
    expect(screen.getByLabelText('CLI para refuerzo')).toHaveValue('opencode');
    expect(screen.getByLabelText('Modelo para refuerzo')).toHaveValue('');
  });

  it('envía 0 si el límite no vale, null si está desmarcado y conserva lo escrito', async () => {
    const user = userEvent.setup();
    updateProjectMock.mockRejectedValue({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: {
        tokenLimit: 'Escribe un número entre 10 000 y 1 000 000 000.',
      },
    });
    await renderSettings();

    await user.click(limite());
    const field = screen.getByLabelText('Tokens por ejecución');
    expect(field).toHaveValue(2000000);

    for (const text of ['', '-5', '1.5']) {
      await fireEvent.input(field, { target: { value: text } });
      await user.click(save());
      await waitFor(() => expect(field).toHaveFocus());
      expect(
        updateProjectMock.mock.lastCall?.[0].config.tokenLimit,
      ).toBe(0);
    }
    expect(field).toHaveAttribute('aria-invalid', 'true');
    expect(
      screen.getByText('Escribe un número entre 10 000 y 1 000 000 000.'),
    ).toBeInTheDocument();

    await fireEvent.input(field, { target: { value: '50000' } });
    await user.click(limite());
    expect(screen.queryByLabelText('Tokens por ejecución')).toBeNull();
    await user.click(limite());
    expect(screen.getByLabelText('Tokens por ejecución')).toHaveValue(50000);

    await user.click(limite());
    await user.type(screen.getByLabelText('Nombre'), ' 2');
    await user.click(save());
    expect(updateProjectMock.mock.lastCall?.[0].config.tokenLimit).toBeNull();
  });

  it('muestra el error del refuerzo junto a su campo y le da el foco', async () => {
    const user = userEvent.setup();
    updateProjectMock.mockRejectedValue({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: { 'models.escalation': 'Elige un modelo.' },
    });
    await renderSettings();

    await user.click(refuerzo());
    await user.click(save());

    const model = screen.getByLabelText('Modelo para refuerzo');
    await waitFor(() => expect(model).toHaveFocus());
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByText('Elige un modelo.', { selector: '.field-error' }))
      .toBeInTheDocument();
  });
});

describe('ProjectSettings: orden de arreglo', () => {
  it('muestra el campo bajo cada comprobación y guarda el arreglo', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      config: makeConfig({
        checks: [{ name: 'formato', command: 'cargo fmt --all --check' }],
      }),
    });
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project);
    const fix = screen.getByLabelText('Orden para arreglarla (opcional)');
    expect(fix).toHaveValue('');

    await user.type(fix, 'cargo fmt --all');
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].config.checks).toEqual([
      {
        name: 'formato',
        command: 'cargo fmt --all --check',
        fix: 'cargo fmt --all',
      },
    ]);
  });

  it('omite al guardar un arreglo vacío o en blanco', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      id: 'p1',
      config: makeConfig({
        checks: [
          {
            name: 'formato',
            command: 'cargo fmt --all --check',
            fix: 'cargo fmt --all',
          },
        ],
      }),
    });
    updateProjectMock.mockImplementation(async (value: Project) => value);

    await renderSettings(project);
    const fix = screen.getByLabelText('Orden para arreglarla (opcional)');
    expect(fix).toHaveValue('cargo fmt --all');

    await user.clear(fix);
    await user.type(fix, '   ');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    const checks = updateProjectMock.mock.calls[0][0].config.checks;
    expect(checks).toEqual([
      { name: 'formato', command: 'cargo fmt --all --check' },
    ]);
    expect('fix' in checks[0]).toBe(false);
  });

  it('ofrece usar el arreglo reconocido solo con el campo vacío y enfoca al rellenarlo', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        checks: [
          { name: 'formato', command: 'cargo fmt --all --check' },
          { name: 'tests', command: 'npm test' },
        ],
      }),
    });

    await renderSettings(project);
    expect(
      screen.getAllByRole('button', { name: /^Usar «/ }),
    ).toHaveLength(1);
    const use = screen.getByRole('button', {
      name: 'Usar «cargo fmt --all»',
    });
    const fix = screen.getAllByLabelText('Orden para arreglarla (opcional)')[0];
    await user.click(use);

    expect(fix).toHaveValue('cargo fmt --all');
    await waitFor(() => expect(fix).toHaveFocus());
    expect(
      screen.queryByRole('button', { name: 'Usar «cargo fmt --all»' }),
    ).not.toBeInTheDocument();

    await user.clear(fix);
    expect(
      screen.getByRole('button', { name: 'Usar «cargo fmt --all»' }),
    ).toBeInTheDocument();
  });

  it('al detectar comandos conserva el arreglo existente y completa el de los formateadores', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        checks: [
          {
            name: 'lint',
            command: 'npm run lint',
            fix: 'npm run lint --fix',
          },
        ],
      }),
    });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: [],
      checks: [
        { name: 'formato', command: 'cargo fmt --all --check' },
        { name: 'tests', command: 'cargo test' },
      ],
    });

    await renderSettings(project);
    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));
    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();

    const fixes = screen.getAllByLabelText('Orden para arreglarla (opcional)');
    expect(fixes[0]).toHaveValue('npm run lint --fix');
    expect(fixes[1]).toHaveValue('cargo fmt --all');
    expect(fixes[2]).toHaveValue('');
    expect(updateProjectMock).not.toHaveBeenCalled();
  });

  it('muestra y enfoca el error del arreglo y lo limpia al editar', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      config: makeConfig({
        checks: [{ name: 'formato', command: 'cargo fmt --all --check' }],
      }),
    });
    updateProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos marcados.',
      fields: {
        'checks.0.fix': 'La orden de arreglo no puede tener saltos de línea.',
      },
    });

    await renderSettings(project);
    const fix = screen.getByLabelText('Orden para arreglarla (opcional)');
    await user.type(fix, 'cargo');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    const error = await screen.findByText(
      'La orden de arreglo no puede tener saltos de línea.',
    );
    expect(fix).toHaveAttribute('aria-invalid', 'true');
    expect(fix).toHaveAttribute('aria-describedby', error.id);
    await waitFor(() => expect(fix).toHaveFocus());

    await user.type(fix, ' fmt --all');
    expect(
      screen.queryByText(
        'La orden de arreglo no puede tener saltos de línea.',
      ),
    ).not.toBeInTheDocument();
    expect(fix).not.toHaveAttribute('aria-invalid');
  });
});
