import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import {
  getRequestDraft,
  getRequestKindDraft,
  setRequestDraft,
  setRequestKindDraft,
} from './drafts';
import { makeConfig, makeProject, makeRunSummary } from '../test/fixtures';
import type { CommandSuggestion, Project, RunList } from './api';

const {
  listRunsMock,
  startRunMock,
  projectBranchesMock,
  updateProjectMock,
  removeProjectMock,
  suggestCommandsMock,
} = vi.hoisted(() => ({
  listRunsMock: vi.fn(),
  startRunMock: vi.fn(),
  projectBranchesMock: vi.fn(),
  updateProjectMock: vi.fn(),
  removeProjectMock: vi.fn(),
  suggestCommandsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    listRuns: listRunsMock,
    startRun: startRunMock,
    projectBranches: projectBranchesMock,
    updateProject: updateProjectMock,
    removeProject: removeProjectMock,
    suggestCommands: suggestCommandsMock,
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
  listRunsMock.mockReset();
  startRunMock.mockReset();
  projectBranchesMock.mockReset();
  updateProjectMock.mockReset();
  removeProjectMock.mockReset();
  suggestCommandsMock.mockReset();
  listRunsMock.mockResolvedValue({ items: [], warnings: [] });
  projectBranchesMock.mockResolvedValue({
    branches: ['main', 'dev'],
    current: 'main',
  });
  suggestCommandsMock.mockResolvedValue({ setup: [], checks: [] });
});

afterEach(() => {
  vi.useRealTimers();
});

function renderView(options: {
  project?: Project;
  openSettingsInitially?: boolean;
  detectOnOpen?: boolean;
  onDetectOnOpenConsumed?: () => void;
  onOpenRun?: (id: string) => void;
} = {}) {
  const project = options.project ?? makeProject();
  const onOpenRun = options.onOpenRun ?? vi.fn();
  const onProjectUpdated = vi.fn();
  const onProjectRemoved = vi.fn();
  const onDetectOnOpenConsumed =
    options.onDetectOnOpenConsumed ?? vi.fn();
  const props = {
    project,
    openSettingsInitially: options.openSettingsInitially ?? false,
    detectOnOpen: options.detectOnOpen ?? false,
    onDetectOnOpenConsumed,
    onOpenRun,
    onProjectUpdated,
    onProjectRemoved,
  };
  const view = render(ProjectView, props);
  return {
    ...view,
    project,
    onOpenRun,
    onDetectOnOpenConsumed,
    props,
  };
}

describe('ProjectView', () => {
  it('muestra las ejecuciones con su estado y los avisos de lectura', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    const runPaused = makeRunSummary({
      id: 'r1',
      request: 'Cambio en pausa',
      phase: { name: 'preparing' },
      working: false,
    });
    const runAwaiting = makeRunSummary({
      id: 'r2',
      title: 'Cambio listo',
      request: 'Petición larga',
      phase: { name: 'awaitingSpec' },
      working: false,
    });
    listRunsMock.mockResolvedValueOnce({
      items: [runPaused, runAwaiting],
      warnings: ['se omite la ejecución rota'],
    });
    const { onOpenRun } = renderView({ project });

    expect(await screen.findByText('se omite la ejecución rota')).toBeInTheDocument();
    expect(screen.getByText('Cambio en pausa')).toBeInTheDocument();
    expect(screen.getByText('Cambio listo')).toBeInTheDocument();
    expect(screen.getByText('En pausa')).toBeInTheDocument();
    expect(screen.getByText('Espera tu aprobación')).toBeInTheDocument();
    expect(listRunsMock).toHaveBeenCalledWith(project.id);

    await user.click(screen.getByRole('button', { name: /Cambio listo/ }));
    expect(onOpenRun).toHaveBeenCalledWith('r2');
  });

  it('muestra el error si no se pueden leer las ejecuciones', async () => {
    listRunsMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudieron leer las ejecuciones.',
    });
    renderView();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudieron leer las ejecuciones.',
    );
    expect(screen.getByText('Todavía no hay ejecuciones en este proyecto.')).toBeInTheDocument();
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
    await user.type(textarea, 'Añade envío gratis');
    expect(getRequestDraft(project.id)).toBe('Añade envío gratis');

    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'Añade envío gratis',
        'change',
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
    expect(getRequestDraft(project.id)).toBe('');
    expect(textarea).toHaveValue('');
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

  it('no toca el borrador de otro proyecto si se cambia durante el envío', async () => {
    const user = userEvent.setup();
    const pending = deferred<string>();
    startRunMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({ id: 'p1' });
    const second = makeProject({ id: 'p2' });
    setRequestDraft('p2', 'Texto del segundo');
    const { onOpenRun, rerender } = renderView({ project: first });

    await user.type(screen.getByLabelText('¿Qué quieres cambiar?'), 'Cambio');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await rerender({ project: second });
    pending.resolve('r1');
    await flushMicrotasks();

    expect(getRequestDraft('p1')).toBe('');
    expect(getRequestDraft('p2')).toBe('Texto del segundo');
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue(
      'Texto del segundo',
    );
    expect(onOpenRun).not.toHaveBeenCalled();
  });

  it('permite elegir Bug, cambia etiqueta y ayuda, y envía el tipo', async () => {
    const user = userEvent.setup();
    const project = makeProject();
    startRunMock.mockResolvedValueOnce('r1');
    const { onOpenRun } = renderView({ project });

    const changeRadio = screen.getByRole('radio', { name: 'Cambio' });
    const bugRadio = screen.getByRole('radio', { name: 'Bug' });
    expect(changeRadio).toBeChecked();
    expect(bugRadio).not.toBeChecked();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toBeInTheDocument();
    expect(
      screen.getByText(
        'Describe el cambio que quieres. Pulsa Cmd+Intro para empezar.',
      ),
    ).toBeInTheDocument();

    await user.click(bugRadio);
    expect(bugRadio).toBeChecked();
    expect(screen.getByLabelText('¿Qué falla?')).toBeInTheDocument();
    expect(
      screen.getByText(
        'Di qué esperabas, qué ocurre y cómo provocarlo. Pulsa Cmd+Intro para empezar.',
      ),
    ).toBeInTheDocument();
    expect(getRequestKindDraft(project.id)).toBe('bug');

    await user.type(screen.getByLabelText('¿Qué falla?'), 'El envío falla');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));

    await waitFor(() =>
      expect(startRunMock).toHaveBeenCalledWith(
        project.id,
        'El envío falla',
        'bug',
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
    expect(getRequestDraft(project.id)).toBe('');
    expect(getRequestKindDraft(project.id)).toBe('change');
    expect(screen.getByRole('radio', { name: 'Cambio' })).toBeChecked();
    expect(screen.getByLabelText('¿Qué quieres cambiar?')).toHaveValue('');
  });

  it('muestra «Bug · » delante del estado en la lista de ejecuciones', async () => {
    const project = makeProject();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          id: 'r1',
          request: 'Bug en el carrito',
          kind: 'bug',
          phase: { name: 'awaitingSpec' },
          working: false,
        }),
        makeRunSummary({
          id: 'r2',
          request: 'Cambio normal',
          kind: 'change',
          phase: { name: 'preparing' },
          working: false,
        }),
      ],
      warnings: [],
    });
    renderView({ project });

    expect(await screen.findByText('Bug · Espera tu aprobación')).toBeInTheDocument();
    expect(screen.getByText('En pausa')).toBeInTheDocument();
    expect(screen.queryByText('Bug · En pausa')).not.toBeInTheDocument();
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
    const { onOpenRun, rerender } = renderView({ project: first });

    await user.click(screen.getByRole('radio', { name: 'Bug' }));
    await user.type(screen.getByLabelText('¿Qué falla?'), 'Fallo del primero');
    await user.click(screen.getByRole('button', { name: 'Empezar' }));
    await rerender({ project: second });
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

  it('abre la configuración sola tras el alta y la pliega cuando se pide', async () => {
    const user = userEvent.setup();
    const closed = renderView();
    await waitFor(() => expect(listRunsMock).toHaveBeenCalled());
    expect(
      screen.queryByRole('button', { name: 'Guardar cambios' }),
    ).not.toBeInTheDocument();
    closed.unmount();

    renderView({ openSettingsInitially: true });
    expect(
      screen.getByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.queryByRole('button', { name: 'Guardar cambios' }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.getByRole('button', { name: 'Guardar cambios' }),
    ).toBeInTheDocument();
  });

  it('lleva la vista a la configuración solo si se abre ya desplegada', async () => {
    const scroll = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scroll;
    try {
      const closed = renderView();
      await waitFor(() => expect(listRunsMock).toHaveBeenCalled());
      await act(flushMicrotasks);
      expect(scroll).not.toHaveBeenCalled();
      closed.unmount();

      renderView({ openSettingsInitially: true });
      await waitFor(() => expect(scroll).toHaveBeenCalledTimes(1));
      expect(scroll.mock.contexts[0]).toBe(
        screen.getByRole('region', { name: 'Configuración' }),
      );
    } finally {
      Element.prototype.scrollIntoView = original;
    }
  });

  it('refresca cada 3 s solo si alguna trabaja y sin solapar consultas', async () => {
    vi.useFakeTimers();
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          phase: { name: 'preparing' },
          working: true,
        }),
      ],
      warnings: [],
    });
    renderView();

    await flushMicrotasks();
    expect(listRunsMock).toHaveBeenCalledTimes(1);
    expect(screen.getByText('Trabajando')).toBeInTheDocument();

    const pending = deferred<RunList>();
    listRunsMock.mockReturnValueOnce(pending.promise);
    await vi.advanceTimersByTimeAsync(3000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(9000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);

    pending.resolve({
      items: [
        makeRunSummary({
          phase: { name: 'preparing' },
          working: false,
        }),
      ],
      warnings: [],
    });
    await flushMicrotasks();

    await vi.advanceTimersByTimeAsync(9000);
    expect(listRunsMock).toHaveBeenCalledTimes(2);
  });

  it('no programa temporizadores si ninguna ejecución trabaja', async () => {
    vi.useFakeTimers();
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [makeRunSummary({ working: false })],
      warnings: [],
    });
    renderView();

    await flushMicrotasks();
    expect(listRunsMock).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(9000);
    expect(listRunsMock).toHaveBeenCalledTimes(1);
  });

  it('no deja temporizadores vivos al desmontar', async () => {
    vi.useFakeTimers();
    listRunsMock.mockReset();
    listRunsMock.mockResolvedValueOnce({
      items: [
        makeRunSummary({
          phase: { name: 'preparing' },
          working: true,
        }),
      ],
      warnings: [],
    });
    const view = renderView();

    await flushMicrotasks();
    expect(listRunsMock).toHaveBeenCalledTimes(1);

    view.unmount();
    await vi.advanceTimersByTimeAsync(9000);
    expect(listRunsMock).toHaveBeenCalledTimes(1);
  });

  it('descarta la respuesta de otro proyecto al cambiar de proyecto', async () => {
    const oldProject = makeProject({ id: 'p1', name: 'Uno' });
    const newProject = makeProject({ id: 'p2', name: 'Dos' });
    const oldPending = deferred<RunList>();
    listRunsMock.mockImplementation((projectId: string) => {
      if (projectId === 'p1') return oldPending.promise;
      return Promise.resolve({
        items: [
          makeRunSummary({ id: 'r2', request: 'Ejecución del proyecto dos' }),
        ],
        warnings: [],
      });
    });
    const view = renderView({ project: oldProject });

    await waitFor(() =>
      expect(listRunsMock).toHaveBeenCalledWith('p1'),
    );

    await view.rerender({ ...view.props, project: newProject });

    await waitFor(() =>
      expect(listRunsMock).toHaveBeenCalledWith('p2'),
    );
    expect(
      await screen.findByText('Ejecución del proyecto dos'),
    ).toBeInTheDocument();

    await act(async () => {
      oldPending.resolve({
        items: [
          makeRunSummary({
            id: 'r1',
            request: 'Ejecución vieja del proyecto uno',
            working: true,
          }),
        ],
        warnings: ['aviso del proyecto uno'],
      });
      await Promise.resolve();
    });

    expect(
      screen.queryByText('Ejecución vieja del proyecto uno'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText('aviso del proyecto uno'),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText('Ejecución del proyecto dos'),
    ).toBeInTheDocument();
  });

  it('avisa junto a Empezar de que no hay comprobaciones guardadas sin impedir enviar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ config: makeConfig({ checks: [] }) });
    startRunMock.mockResolvedValueOnce('r1');
    const { onOpenRun } = renderView({ project });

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
      ),
    );
    expect(onOpenRun).toHaveBeenCalledWith('r1');
  });

  it('avisa de configuración sin guardar al editar, desplegar, plegar y guardar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Original' });
    updateProjectMock.mockImplementation(async (value: Project) => value);
    const view = renderView({ project });
    const unsaved =
      'Hay cambios de configuración sin guardar: no se usarán.';
    const noChecks =
      'Este proyecto no tiene comprobaciones: el cambio no se verificará.';

    expect(screen.getByText(noChecks)).toBeInTheDocument();
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Nuevo');
    expect(await screen.findByText(unsaved)).toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Añadir comprobación' }),
    );
    await user.type(
      screen.getByLabelText('Nombre de la comprobación 1'),
      'tests',
    );
    await user.type(
      screen.getByLabelText('Comando de la comprobación 1'),
      'npm test',
    );
    expect(screen.getByText(unsaved)).toBeInTheDocument();
    expect(screen.getByText(noChecks)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.queryByLabelText('Nombre de la comprobación 1'),
    ).not.toBeInTheDocument();
    expect(screen.getByText(unsaved)).toBeInTheDocument();
    expect(screen.getByText(noChecks)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.getByLabelText('Nombre de la comprobación 1'),
    ).toHaveValue('tests');
    await user.click(screen.getByRole('button', { name: 'Guardar cambios' }));

    await waitFor(() =>
      expect(screen.queryByText(unsaved)).not.toBeInTheDocument(),
    );
    expect(screen.getByText(noChecks)).toBeInTheDocument();

    const saved = updateProjectMock.mock.calls[0][0] as Project;
    await view.rerender({ ...view.props, project: saved });
    expect(screen.queryByText(noChecks)).not.toBeInTheDocument();
  });

  it('el aviso sin guardar sigue con la configuración plegada al remontar la vista', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Original' });
    const first = renderView({ project });

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    const name = screen.getByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'Borrador');
    expect(
      await screen.findByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    renderView({ project });
    expect(
      screen.getByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Guardar cambios' }),
    ).not.toBeInTheDocument();
  });

  it('al abrir tras un alta detecta una vez y no repite al plegar o desplegar', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p1', name: 'Tienda' });
    suggestCommandsMock.mockResolvedValueOnce({
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });
    const { onDetectOnOpenConsumed } = renderView({
      project,
      openSettingsInitially: true,
      detectOnOpen: true,
    });

    expect(
      await screen.findByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).toBeInTheDocument();
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);
    expect(suggestCommandsMock).toHaveBeenCalledWith('p1');
    expect(onDetectOnOpenConsumed).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    expect(
      await screen.findByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(
      screen.queryByLabelText('Comando de preparación 1'),
    ).not.toBeInTheDocument();
    expect(
      screen.getByText(
        'Hay cambios de configuración sin guardar: no se usarán.',
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Configuración' }));
    expect(screen.getByLabelText('Comando de preparación 1')).toHaveValue(
      'npm ci',
    );
    await flushMicrotasks();
    expect(suggestCommandsMock).toHaveBeenCalledTimes(1);
  });

  it('con detectOnOpen apagado no lanza la detección automática', async () => {
    await renderView();
    await flushMicrotasks();
    expect(suggestCommandsMock).not.toHaveBeenCalled();
  });

  it('descarta la respuesta de detección de otro proyecto también en la vista', async () => {
    const user = userEvent.setup();
    const pending = deferred<CommandSuggestion>();
    suggestCommandsMock.mockReturnValueOnce(pending.promise);
    const first = makeProject({ id: 'p1', name: 'Uno' });
    const second = makeProject({ id: 'p2', name: 'Dos' });
    const view = renderView({
      project: first,
      openSettingsInitially: true,
    });

    await user.click(screen.getByRole('button', { name: 'Detectar comandos' }));
    await view.rerender({
      ...view.props,
      project: second,
      openSettingsInitially: true,
    });
    pending.resolve({
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });
    await flushMicrotasks();

    expect(screen.getByRole('heading', { name: 'Dos', level: 1 })).toBeInTheDocument();
    expect(
      screen.queryByText(
        'Comandos detectados en el repositorio. Revísalos y guarda.',
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText('Comando de preparación 1'),
    ).not.toBeInTheDocument();
  });
});
