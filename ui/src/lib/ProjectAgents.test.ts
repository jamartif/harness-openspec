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
import ProjectAgents from './ProjectAgents.svelte';
import { resetModels } from './models.svelte';
import { defaultModelLists, makeProject } from '../test/fixtures';
import type {
  ActiveSkill,
  AgentTemplate,
  Project,
  ProjectAgent,
} from './api';

const {
  agentTemplatesMock,
  saveAgentMock,
  deleteAgentMock,
  listModelsMock,
} = vi.hoisted(() => ({
  agentTemplatesMock: vi.fn(),
  saveAgentMock: vi.fn(),
  deleteAgentMock: vi.fn(),
  listModelsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    agentTemplates: agentTemplatesMock,
    saveAgent: saveAgentMock,
    deleteAgent: deleteAgentMock,
    listModels: listModelsMock,
  };
});

function skill(overrides: Partial<ActiveSkill> = {}): ActiveSkill {
  return {
    id: 'claude:diseno',
    name: 'Diseño',
    description: 'Guía de interfaz',
    origin: { kind: 'claude', label: 'Claude' },
    hash: 'h1',
    roles: ['implementer'],
    includeDocuments: false,
    instructionsChars: 400,
    documentsChars: 0,
    ...overrides,
  };
}

function agent(overrides: Partial<ProjectAgent> = {}): ProjectAgent {
  return {
    id: 'g1',
    name: 'Seguridad',
    instructions: 'Busca inyecciones.',
    kind: 'reviewer',
    paths: [],
    stages: ['diff'],
    choice: null,
    skills: ['claude:seguridad'],
    ...overrides,
  };
}

function template(overrides: Partial<AgentTemplate> = {}): AgentTemplate {
  return {
    id: 'claude:seguridad',
    name: 'Seguridad',
    description: 'Revisa inyecciones',
    origin: { kind: 'claude', label: 'Claude' },
    location: '/home/u/.claude/agents/seguridad.md',
    instructions: 'Busca fallos.',
    warnings: [],
    problem: null,
    ...overrides,
  };
}

function projectWith(overrides: Partial<Project> = {}): Project {
  return makeProject({
    id: 'p1',
    name: 'Tienda',
    skills: [
      skill({ id: 'claude:diseno', name: 'Diseño', roles: ['implementer'] }),
      skill({
        id: 'claude:seguridad',
        name: 'Seguridad',
        roles: ['reviewer'],
      }),
      skill({ id: 'own:libre', name: 'Libre', roles: [] }),
    ],
    ...overrides,
  });
}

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
  });
}

function cardOf(name: string): HTMLElement {
  return screen.getByRole('article', { name });
}

beforeEach(() => {
  localStorage.clear();
  agentTemplatesMock.mockReset();
  saveAgentMock.mockReset();
  deleteAgentMock.mockReset();
  listModelsMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(defaultModelLists());
  agentTemplatesMock.mockResolvedValue([]);
  saveAgentMock.mockResolvedValue([]);
  deleteAgentMock.mockResolvedValue([]);
});

describe('ProjectAgents: lista y formulario', () => {
  it('explica para qué sirven, enfoca el título y devuelve el foco al cerrar el formulario', async () => {
    const user = userEvent.setup();
    render(ProjectAgents, { project: projectWith() });

    const heading = await screen.findByRole('heading', {
      level: 1,
      name: 'Agentes de Tienda',
    });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(
      screen.getByText(/Crea un agente con sus instrucciones/),
    ).toBeInTheDocument();

    const create = screen.getByRole('button', { name: 'Crear agente' });
    await user.click(create);
    const name = screen.getByLabelText('Nombre');
    await waitFor(() => expect(name).toHaveFocus());
    expect(screen.getByRole('radio', { name: 'Revisar' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'El resultado' })).toBeChecked();
    expect(
      screen.getByRole('checkbox', { name: 'La propuesta' }),
    ).not.toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'Seguridad' })).toBeChecked();
    expect(
      screen.getByRole('checkbox', { name: 'Diseño' }),
    ).not.toBeChecked();

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    await waitFor(() => expect(create).toHaveFocus());
    expect(screen.queryByLabelText('Nombre')).not.toBeInTheDocument();
  });

  it('crea un agente, pinta los errores por campo y enfoca el primero', async () => {
    const user = userEvent.setup();
    const created = agent({ id: 'g2', name: 'Revisora', instructions: 'Mira los cambios.' });
    saveAgentMock
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'Revisa los campos.',
        fields: {
          name: 'Escribe un nombre.',
          stages: 'Elige qué revisa.',
          instructions: 'Escribe sus instrucciones.',
          choice: 'Elige un modelo.',
        },
      })
      .mockResolvedValueOnce([created]);
    const onAgentsChanged = vi.fn();
    render(ProjectAgents, { project: projectWith(), onAgentsChanged });

    await user.click(await screen.findByRole('button', { name: 'Crear agente' }));
    await screen.findByLabelText('Nombre');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los campos.',
    );
    expect(screen.getByText('Escribe un nombre.')).toBeInTheDocument();
    expect(screen.getByText('Elige qué revisa.')).toBeInTheDocument();
    expect(screen.getByText('Escribe sus instrucciones.')).toBeInTheDocument();
    expect(await screen.findByText('Elige un modelo.')).toBeInTheDocument();

    const name = screen.getByLabelText('Nombre');
    await waitFor(() => expect(name).toHaveFocus());
    expect(name).toHaveAttribute('aria-invalid', 'true');
    const describedBy = name.getAttribute('aria-describedby');
    expect(describedBy).toBeTruthy();
    expect(document.getElementById(describedBy!)).toHaveTextContent(
      'Escribe un nombre.',
    );
    const stages = screen.getByRole('checkbox', { name: 'El resultado' });
    expect(stages).toHaveAttribute('aria-describedby');
    expect(
      document.getElementById(stages.getAttribute('aria-describedby')!),
    ).toHaveTextContent('Elige qué revisa.');

    const instructions = screen.getByLabelText('Instrucciones');
    const instructionsError = instructions.getAttribute('aria-describedby');
    expect(document.getElementById(instructionsError!)).toHaveTextContent(
      'Escribe sus instrucciones.',
    );

    await user.type(name, 'Revisora');
    await user.type(instructions, 'Mira los cambios.');
    await user.click(screen.getByRole('radio', { name: 'El del proyecto' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() =>
      expect(saveAgentMock).toHaveBeenLastCalledWith('p1', {
        id: null,
        name: 'Revisora',
        instructions: 'Mira los cambios.',
        kind: 'reviewer',
        paths: [],
        stages: ['diff'],
        choice: null,
        skills: ['claude:seguridad'],
      }),
    );
    expect(onAgentsChanged).toHaveBeenCalledWith([created]);
    expect(
      await screen.findByRole('article', { name: 'Revisora' }),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText('Nombre')).not.toBeInTheDocument();
  });

  it('crea un implementador con rutas, modelo propio y skills de su función', async () => {
    const user = userEvent.setup();
    const created = agent({
      id: 'g2',
      name: 'UI',
      kind: 'implementer',
      paths: ['ui/', '*.svelte'],
      stages: [],
      choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
      skills: ['claude:diseno'],
    });
    saveAgentMock.mockResolvedValueOnce([created]);
    render(ProjectAgents, { project: projectWith() });

    await user.click(await screen.findByRole('button', { name: 'Crear agente' }));
    await user.type(screen.getByLabelText('Nombre'), 'UI');
    await user.type(screen.getByLabelText('Instrucciones'), 'Haz interfaz.');
    await user.click(screen.getByRole('radio', { name: 'Implementar' }));

    expect(screen.getByRole('checkbox', { name: 'Diseño' })).toBeChecked();
    expect(
      screen.getByRole('checkbox', { name: 'Seguridad' }),
    ).not.toBeChecked();
    expect(
      screen.getByText(/Hará las tareas que toquen estas rutas/),
    ).toBeInTheDocument();

    const paths = screen.getByLabelText('Rutas');
    await fireEvent.input(paths, {
      target: { value: ' ui/ \n\n*.svelte\nui/\r\n' },
    });

    await user.click(screen.getByRole('radio', { name: 'Otro' }));
    const cli = await screen.findByLabelText('CLI para implementar');
    await user.selectOptions(cli, 'claude');
    const model = screen.getByLabelText('Modelo para implementar');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'Sonnet 5.6' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'claude-sonnet-5-6');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() =>
      expect(saveAgentMock).toHaveBeenCalledWith('p1', {
        id: null,
        name: 'UI',
        instructions: 'Haz interfaz.',
        kind: 'implementer',
        paths: ['ui/', '*.svelte'],
        stages: [],
        choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
        skills: ['claude:diseno'],
      }),
    );
    const card = await screen.findByRole('article', { name: 'UI' });
    expect(
      within(card).getByText('Implementa las tareas que toquen ui/, *.svelte'),
    ).toBeInTheDocument();
    expect(
      within(card).getByText('Claude · claude-sonnet-5-6'),
    ).toBeInTheDocument();
    expect(within(card).getByText('Skills: Diseño')).toBeInTheDocument();
  });

  it('parte de una definición con avisos, del repositorio y con problema', async () => {
    const user = userEvent.setup();
    const repo = template({
      id: 'repo:seguridad',
      name: 'Seguridad',
      description: '<b>Revisa</b> inyecciones',
      origin: { kind: 'repository', label: 'Repositorio' },
      location: '/repo/.claude/agents/seguridad.md',
      instructions: '<script>alert("x")</script>\nBusca fallos.',
      warnings: ['commands', 'tools'],
    });
    const rota = template({
      id: 'claude:rota',
      name: 'Rota',
      origin: { kind: 'claude', label: 'Claude' },
      problem: 'unreadable',
    });
    agentTemplatesMock.mockResolvedValue([rota, repo]);
    saveAgentMock.mockResolvedValueOnce([
      agent({ id: 'g2', name: 'Seguridad', instructions: repo.instructions }),
    ]);
    render(ProjectAgents, { project: projectWith() });

    await user.click(
      await screen.findByRole('button', { name: 'Partir de uno existente' }),
    );
    expect(agentTemplatesMock).toHaveBeenCalledWith('p1');
    expect(
      await screen.findByRole('heading', { level: 3, name: 'Repositorio' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('heading', { level: 3, name: 'Claude' }),
    ).toBeInTheDocument();
    const rotaCard = screen.getByText('Rota').closest('li')!;
    expect(within(rotaCard).getByText('No se puede leer.')).toBeInTheDocument();
    expect(
      within(rotaCard).queryByRole('button', { name: 'Usar' }),
    ).not.toBeInTheDocument();

    const repoCard = screen.getByText('Seguridad').closest('li')!;
    expect(
      within(repoCard).getByText('<b>Revisa</b> inyecciones'),
    ).toBeInTheDocument();
    expect(document.querySelector('b')).toBeNull();
    await user.click(within(repoCard).getByRole('button', { name: 'Usar' }));

    expect(await screen.findByDisplayValue('Seguridad')).toBeInTheDocument();
    const instructions = screen.getByLabelText('Instrucciones');
    expect(instructions).toHaveValue(
      '<script>alert("x")</script>\nBusca fallos.',
    );
    expect(document.querySelector('script')).toBeNull();
    expect(
      screen.getByText(
        'Pide ejecutar comandos. No tendrá terminal: esa parte no funcionará.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Declara herramientas propias. No se le darán.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de guardarla.',
      ),
    ).toBeInTheDocument();
    expect(saveAgentMock).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() =>
      expect(saveAgentMock).toHaveBeenCalledWith('p1', {
        id: null,
        name: 'Seguridad',
        instructions: '<script>alert("x")</script>\nBusca fallos.',
        kind: 'reviewer',
        paths: [],
        stages: ['diff'],
        choice: null,
        skills: ['claude:seguridad'],
      }),
    );
  });

  it('edita un agente con su texto actual y vuelve el foco a Editar', async () => {
    const user = userEvent.setup();
    const existing = agent({
      id: 'g1',
      name: 'Seguridad',
      instructions: 'Busca inyecciones.',
      stages: ['spec', 'diff'],
      choice: {
        cli: 'claude',
        model: 'claude-sonnet-5-6',
        effort: 'high',
      },
      skills: ['claude:seguridad'],
    });
    const updated = {
      ...existing,
      name: 'Seguridad Web',
      stages: ['diff' as const],
    };
    saveAgentMock.mockResolvedValueOnce([updated]);
    render(ProjectAgents, {
      project: projectWith({ agents: [existing] }),
    });

    const card = await screen.findByRole('article', { name: 'Seguridad' });
    expect(
      within(card).getByText('Revisa la propuesta y el resultado'),
    ).toBeInTheDocument();
    expect(
      within(card).getByText('Claude · claude-sonnet-5-6 · esfuerzo high'),
    ).toBeInTheDocument();
    expect(within(card).getByText('Skills: Seguridad')).toBeInTheDocument();

    const edit = within(card).getByRole('button', { name: 'Editar' });
    await user.click(edit);
    const name = await screen.findByLabelText('Nombre');
    await waitFor(() => expect(name).toHaveFocus());
    expect(name).toHaveValue('Seguridad');
    expect(screen.getByRole('radio', { name: 'Revisar' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'La propuesta' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'El resultado' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Otro' })).toBeChecked();
    expect(await screen.findByLabelText('CLI para revisar')).toHaveValue(
      'claude',
    );
    expect(screen.getByLabelText('Modelo para revisar')).toHaveValue(
      'claude-sonnet-5-6',
    );
    expect(screen.getByLabelText('Instrucciones')).toHaveValue(
      'Busca inyecciones.',
    );

    await user.clear(name);
    await user.type(name, 'Seguridad Web');
    await user.click(screen.getByRole('checkbox', { name: 'La propuesta' }));
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() =>
      expect(saveAgentMock).toHaveBeenCalledWith('p1', {
        id: 'g1',
        name: 'Seguridad Web',
        instructions: 'Busca inyecciones.',
        kind: 'reviewer',
        paths: [],
        stages: ['diff'],
        choice: {
          cli: 'claude',
          model: 'claude-sonnet-5-6',
          effort: 'high',
        },
        skills: ['claude:seguridad'],
      }),
    );
    await screen.findByRole('article', { name: 'Seguridad Web' });
    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Editar' }),
      ).toHaveFocus(),
    );
  });

  it('borra con confirmación, muestra el error y quita el agente al confirmar', async () => {
    const user = userEvent.setup();
    const existing = agent();
    deleteAgentMock
      .mockRejectedValueOnce({ code: 'other', message: 'No se pudo borrar.' })
      .mockResolvedValueOnce([]);
    const onAgentsChanged = vi.fn();
    render(ProjectAgents, {
      project: projectWith({ agents: [existing] }),
      onAgentsChanged,
    });

    const card = await screen.findByRole('article', { name: 'Seguridad' });
    await user.click(within(card).getByRole('button', { name: 'Borrar' }));
    let dialog = screen.getByRole('dialog', {
      name: '¿Borrar el agente «Seguridad»?',
    });
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(deleteAgentMock).not.toHaveBeenCalled();

    await user.click(within(card).getByRole('button', { name: 'Borrar' }));
    dialog = screen.getByRole('dialog', {
      name: '¿Borrar el agente «Seguridad»?',
    });
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'No se pudo borrar.',
    );
    expect(dialog).toBeInTheDocument();
    expect(deleteAgentMock).toHaveBeenCalledWith('p1', 'g1');

    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    await waitFor(() =>
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument(),
    );
    expect(onAgentsChanged).toHaveBeenLastCalledWith([]);
    expect(
      screen.queryByRole('article', { name: 'Seguridad' }),
    ).not.toBeInTheDocument();
  });

  it('descarta respuestas tardías de definiciones al cambiar de proyecto', async () => {
    const user = userEvent.setup();
    const pending = deferred<AgentTemplate[]>();
    const first = projectWith({ id: 'p1', name: 'Uno' });
    const second = projectWith({ id: 'p2', name: 'Dos' });
    const tardia = template({ id: 'viejo', name: 'Vieja' });
    const nueva = template({ id: 'nuevo', name: 'Nueva' });
    agentTemplatesMock.mockImplementation((id: string) =>
      id === 'p1' ? pending.promise : Promise.resolve([nueva]),
    );
    const view = render(ProjectAgents, { project: first });
    await user.click(
      await screen.findByRole('button', { name: 'Partir de uno existente' }),
    );
    expect(screen.getByText('Cargando definiciones…')).toBeInTheDocument();

    await view.rerender({ project: second });
    await screen.findByRole('heading', { name: 'Agentes de Dos' });
    await user.click(
      screen.getByRole('button', { name: 'Partir de uno existente' }),
    );
    expect(await screen.findByText('Nueva')).toBeInTheDocument();

    await act(async () => {
      pending.resolve([tardia]);
    });
    await flushMicrotasks();
    expect(screen.getByText('Nueva')).toBeInTheDocument();
    expect(screen.queryByText('Vieja')).not.toBeInTheDocument();
  });
});
