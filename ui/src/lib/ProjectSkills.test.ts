import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act as svelteAct, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ProjectSkills from './ProjectSkills.svelte';
import { makeProject } from '../test/fixtures';
import type {
  ProjectSkill,
  Role,
  SkillInfo,
  SkillSnapshot,
} from './api';

const {
  projectSkillsMock,
  readSkillMock,
  activateSkillMock,
  deactivateSkillMock,
  saveOwnSkillMock,
  importSkillMock,
  deleteOwnSkillMock,
  pickFolderMock,
} = vi.hoisted(() => ({
  projectSkillsMock: vi.fn(),
  readSkillMock: vi.fn(),
  activateSkillMock: vi.fn(),
  deactivateSkillMock: vi.fn(),
  saveOwnSkillMock: vi.fn(),
  importSkillMock: vi.fn(),
  deleteOwnSkillMock: vi.fn(),
  pickFolderMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    projectSkills: projectSkillsMock,
    readSkill: readSkillMock,
    activateSkill: activateSkillMock,
    deactivateSkill: deactivateSkillMock,
    saveOwnSkill: saveOwnSkillMock,
    importSkill: importSkillMock,
    deleteOwnSkill: deleteOwnSkillMock,
    pickFolder: pickFolderMock,
  };
});

const project = makeProject({ id: 'p1', name: 'Tienda' });

function info(overrides: Partial<SkillInfo> = {}): SkillInfo {
  return {
    id: 'claude:diseno',
    name: 'Diseño',
    description: 'Guía de interfaz',
    origin: { kind: 'claude', label: 'Claude' },
    location: '/home/u/.claude/skills/diseno',
    hash: 'h1',
    instructionsChars: 400,
    documentsChars: 0,
    documents: [],
    documentsTooLarge: false,
    omitted: [],
    omittedCount: 0,
    warnings: [],
    problem: null,
    ...overrides,
  };
}

function active(
  overrides: Partial<ProjectSkill> = {},
): ProjectSkill {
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
    status: 'current',
    ...overrides,
  };
}

function snapshot(overrides: Partial<SkillSnapshot> = {}): SkillSnapshot {
  return {
    name: 'Diseño',
    description: 'Guía de interfaz',
    instructions: 'Usa una jerarquía clara.',
    documents: [],
    ...overrides,
  };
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

function renderSkills() {
  return render(ProjectSkills, { project });
}

function cardOf(name: string): HTMLElement {
  return screen.getByRole('article', { name });
}

beforeEach(() => {
  localStorage.clear();
  projectSkillsMock.mockReset();
  readSkillMock.mockReset();
  activateSkillMock.mockReset();
  deactivateSkillMock.mockReset();
  saveOwnSkillMock.mockReset();
  importSkillMock.mockReset();
  deleteOwnSkillMock.mockReset();
  pickFolderMock.mockReset();

  projectSkillsMock.mockResolvedValue({ available: [], active: [] });
  readSkillMock.mockResolvedValue(snapshot());
  activateSkillMock.mockResolvedValue([]);
  deactivateSkillMock.mockResolvedValue([]);
  saveOwnSkillMock.mockResolvedValue('own:nueva');
  importSkillMock.mockResolvedValue('own:importada');
  deleteOwnSkillMock.mockResolvedValue(undefined);
  pickFolderMock.mockResolvedValue(null);
});

afterEach(() => {
  vi.useRealTimers();
});

describe('ProjectSkills: lista', () => {
  it('muestra las activas, las disponibles agrupadas y enfoca el título', async () => {
    const activa = active({
      id: 'claude:activa',
      name: 'Activa Clara',
      origin: { kind: 'claude', label: 'Claude' },
      roles: ['drafter', 'reviewer'],
      includeDocuments: false,
      instructionsChars: 800,
      documentsChars: 800,
    });
    const activaInfo = info({
      id: 'claude:activa',
      name: 'Activa Clara',
      origin: { kind: 'claude', label: 'Claude' },
      documents: ['guia.md', 'extra.md'],
      documentsChars: 800,
      instructionsChars: 800,
    });
    const own = info({
      id: 'own:mia',
      name: 'Mía',
      description: 'Propia',
      origin: { kind: 'own', label: 'Tuya' },
    });
    const repo = info({
      id: 'repo:reglas',
      name: 'Reglas',
      description: 'Del repositorio',
      origin: { kind: 'repository', label: 'Repositorio' },
    });
    const rota = info({
      id: 'claude:rota',
      name: 'Rota',
      description: 'No se puede leer',
      origin: { kind: 'claude', label: 'Claude' },
      problem: 'unreadable',
    });
    projectSkillsMock.mockResolvedValue({
      available: [activaInfo, rota, repo, own],
      active: [activa],
    });

    renderSkills();

    const heading = await screen.findByRole('heading', {
      level: 1,
      name: 'Skills de Tienda',
    });
    await waitFor(() => expect(heading).toHaveFocus());

    const card = cardOf('Activa Clara');
    expect(within(card).getByText('Claude')).toBeInTheDocument();
    expect(within(card).getByRole('checkbox', { name: 'Redactar' })).toBeChecked();
    expect(
      within(card).getByRole('checkbox', { name: 'Implementar' }),
    ).not.toBeChecked();
    expect(within(card).getByRole('checkbox', { name: 'Revisar' })).toBeChecked();
    expect(
      within(card).getByRole('checkbox', {
        name: 'Incluir sus 2 documentos',
      }),
    ).not.toBeChecked();
    expect(
      within(card).getByText('≈ 200 tokens por llamada'),
    ).toBeInTheDocument();
    expect(within(card).getByRole('button', { name: 'Ver' })).toBeInTheDocument();
    expect(
      within(card).getByRole('button', { name: 'Quitar' }),
    ).toBeInTheDocument();

    const availableSection = screen.getByRole('region', {
      name: 'Disponibles',
    });
    const groupTitles = within(availableSection)
      .getAllByRole('heading', { level: 3 })
      .map((item) => item.textContent?.trim());
    expect(groupTitles).toEqual(['Tuya', 'Repositorio', 'Claude']);

    const mia = screen.getByText('Mía').closest('li')!;
    expect(within(mia).getByRole('button', { name: 'Ver y activar' })).toBeInTheDocument();
    expect(within(mia).getByRole('button', { name: 'Editar' })).toBeInTheDocument();
    expect(within(mia).getByRole('button', { name: 'Borrar' })).toBeInTheDocument();

    const rotaLi = screen.getByText('Rota').closest('li')!;
    expect(within(rotaLi).getByText('No se puede leer.')).toBeInTheDocument();
    expect(
      within(rotaLi).queryByRole('button', { name: 'Ver y activar' }),
    ).not.toBeInTheDocument();

    expect(screen.queryByText('Activa Clara', { selector: 'h4' })).not.toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: 'Ver y activar' })).toHaveLength(2);
  });

  it('busca al momento por nombre, descripción y origen sin distinguir mayúsculas ni acentos', async () => {
    const user = userEvent.setup();
    projectSkillsMock.mockResolvedValue({
      available: [
        info({
          id: 'claude:diseno',
          name: 'Diseño de interfaz',
          description: 'Guía accesible',
          origin: { kind: 'claude', label: 'Claude' },
        }),
        info({
          id: 'codex:pruebas',
          name: 'Pruebas',
          description: 'Tests del proyecto',
          origin: { kind: 'codex', label: 'Codex' },
        }),
      ],
      active: [],
    });
    renderSkills();
    const search = await screen.findByRole('searchbox', { name: 'Buscar' });

    await user.type(search, 'diseno');
    expect(screen.getByText('Diseño de interfaz')).toBeInTheDocument();
    expect(screen.queryByText('Pruebas')).not.toBeInTheDocument();

    await user.clear(search);
    await user.type(search, 'ACCESIBLE');
    expect(screen.getByText('Diseño de interfaz')).toBeInTheDocument();
    expect(screen.queryByText('Pruebas')).not.toBeInTheDocument();

    await user.clear(search);
    await user.type(search, 'codex');
    expect(screen.getByText('Pruebas')).toBeInTheDocument();
    expect(screen.queryByText('Diseño de interfaz')).not.toBeInTheDocument();

    await user.clear(search);
    await user.type(search, 'no existe');
    expect(
      screen.getByText('Ninguna skill coincide con la búsqueda.'),
    ).toBeInTheDocument();
  });

  it('avisa cuando las skills activas de una función pasan de 20.000 tokens', async () => {
    projectSkillsMock.mockResolvedValue({
      available: [],
      active: [
        active({
          id: 'claude:a',
          name: 'A',
          roles: ['implementer'],
          instructionsChars: 82000,
        }),
        active({
          id: 'claude:b',
          name: 'B',
          roles: ['implementer'],
          instructionsChars: 82000,
        }),
      ],
    });
    renderSkills();

    expect(
      await screen.findByText(
        'Las skills activas de Implementar gastan ≈ 41.000 tokens en cada llamada.',
      ),
    ).toBeInTheDocument();
  });

  it('muestra el aviso de versión nueva, abre el detalle con Actualizar y actualiza', async () => {
    const user = userEvent.setup();
    const act = active({
      id: 'claude:cambia',
      name: 'Cambia',
      hash: 'h1',
      roles: ['reviewer'],
      status: 'changed',
    });
    const nueva = info({
      id: 'claude:cambia',
      name: 'Cambia',
      hash: 'h2',
    });
    projectSkillsMock.mockResolvedValue({
      available: [nueva],
      active: [act],
    });
    readSkillMock.mockResolvedValue(snapshot({ name: 'Cambia', instructions: 'Nueva versión' }));
    activateSkillMock.mockResolvedValue([
      { ...act, hash: 'h2', status: 'current' },
    ]);

    renderSkills();
    const card = await screen.findByRole('article', { name: 'Cambia' });
    expect(within(card).getByText('Hay una versión nueva.')).toBeInTheDocument();
    await user.click(
      within(card).getByRole('button', { name: 'Ver la versión nueva' }),
    );

    expect(
      await screen.findByRole('heading', { level: 2, name: 'Cambia' }),
    ).toBeInTheDocument();
    expect(readSkillMock).toHaveBeenCalledWith('p1', 'claude:cambia', 'available');
    expect(
      screen.getByRole('checkbox', { name: 'Revisar' }),
    ).toBeChecked();
    await user.click(screen.getByRole('button', { name: 'Actualizar' }));

    await waitFor(() =>
      expect(activateSkillMock).toHaveBeenCalledWith(
        'p1',
        'claude:cambia',
        'h2',
        ['reviewer'],
        false,
      ),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole('heading', { level: 2, name: 'Cambia' }),
      ).not.toBeInTheDocument(),
    );
    expect(await screen.findByRole('article', { name: 'Cambia' })).toBeInTheDocument();
  });

  it('explica cuando la skill desapareció y sigue mostrando la copia activa', async () => {
    projectSkillsMock.mockResolvedValue({
      available: [],
      active: [
        active({
          id: 'claude:falta',
          name: 'Falta',
          status: 'missing',
        }),
      ],
    });
    renderSkills();

    const card = await screen.findByRole('article', { name: 'Falta' });
    expect(
      within(card).getByText(
        'Ya no está donde estaba. Se sigue usando la copia guardada.',
      ),
    ).toBeInTheDocument();
    expect(
      within(card).queryByRole('button', { name: 'Ver la versión nueva' }),
    ).not.toBeInTheDocument();
  });

  it('Ver una activa lee su copia guardada y muestra el contenido', async () => {
    const user = userEvent.setup();
    const act = active({ id: 'claude:activa', name: 'Activa', hash: 'h1' });
    projectSkillsMock.mockResolvedValue({
      available: [info({ id: act.id, name: 'Activa' })],
      active: [act],
    });
    readSkillMock.mockResolvedValue(
      snapshot({ name: 'Activa', instructions: 'Contenido guardado' }),
    );
    renderSkills();

    const card = await screen.findByRole('article', { name: 'Activa' });
    await user.click(within(card).getByRole('button', { name: 'Ver' }));

    expect(
      await screen.findByRole('heading', { level: 2, name: 'Activa' }),
    ).toBeInTheDocument();
    expect(readSkillMock).toHaveBeenCalledWith('p1', 'claude:activa', 'active');
    expect(document.querySelector('.skill-instructions')).toHaveTextContent(
      'Contenido guardado',
    );
    expect(
      screen.queryByRole('button', { name: 'Activar' }),
    ).not.toBeInTheDocument();
  });
});

describe('ProjectSkills: guardar al momento', () => {
  it('guarda una función al cambiarla, deshabilita mientras guarda y aplica la respuesta', async () => {
    const user = userEvent.setup();
    const act = active({
      roles: ['implementer', 'drafter'],
      hash: 'h1',
    });
    projectSkillsMock.mockResolvedValue({
      available: [info({ id: act.id })],
      active: [act],
    });
    const pending = deferred<ProjectSkill[]>();
    activateSkillMock.mockReturnValue(pending.promise);

    renderSkills();
    const card = await screen.findByRole('article', { name: 'Diseño' });
    const implementar = within(card).getByRole('checkbox', {
      name: 'Implementar',
    });
    await user.click(implementar);

    expect(activateSkillMock).toHaveBeenCalledWith(
      'p1',
      'claude:diseno',
      'h1',
      ['drafter'],
      false,
    );
    expect(implementar).not.toBeChecked();
    expect(implementar).toBeDisabled();
    expect(within(card).getByRole('checkbox', { name: 'Redactar' })).toBeDisabled();
    expect(within(card).getByRole('button', { name: 'Ver' })).toBeDisabled();
    expect(within(card).getByRole('button', { name: 'Quitar' })).toBeDisabled();

    await svelteAct(async () => {
      pending.resolve([{ ...act, roles: ['drafter'] }]);
    });
    await waitFor(() => expect(implementar).toBeEnabled());
    expect(implementar).not.toBeChecked();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('vuelve al valor anterior y muestra el error si falla el guardado', async () => {
    const user = userEvent.setup();
    const act = active({
      roles: ['implementer', 'drafter'],
      includeDocuments: false,
      documentsChars: 800,
    });
    projectSkillsMock.mockResolvedValue({
      available: [
        info({
          id: act.id,
          documents: ['a.md', 'b.md'],
          documentsChars: 800,
        }),
      ],
      active: [act],
    });
    activateSkillMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo guardar el cambio.',
    });

    renderSkills();
    const card = await screen.findByRole('article', { name: 'Diseño' });
    const implementar = within(card).getByRole('checkbox', {
      name: 'Implementar',
    });
    await user.click(implementar);

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo guardar el cambio.',
    );
    expect(implementar).toBeChecked();
    expect(implementar).toBeEnabled();

    activateSkillMock.mockRejectedValueOnce({
      code: 'other',
      message: 'Tampoco se pudieron incluir.',
    });
    const documentos = within(card).getByRole('checkbox', {
      name: 'Incluir sus 2 documentos',
    });
    await user.click(documentos);

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Tampoco se pudieron incluir.',
    );
    expect(activateSkillMock).toHaveBeenLastCalledWith(
      'p1',
      'claude:diseno',
      'h1',
      ['implementer', 'drafter'],
      true,
    );
    expect(documentos).not.toBeChecked();
    expect(documentos).toBeEnabled();
  });

  it('permite quitar la última función y explica que solo la usan los agentes', async () => {
    const user = userEvent.setup();
    const act = active({ roles: ['implementer'] });
    projectSkillsMock.mockResolvedValue({
      available: [info({ id: act.id })],
      active: [act],
    });
    activateSkillMock.mockResolvedValueOnce([{ ...act, roles: [] }]);
    renderSkills();

    const card = await screen.findByRole('article', { name: 'Diseño' });
    const implementar = within(card).getByRole('checkbox', {
      name: 'Implementar',
    });
    await user.click(implementar);

    await waitFor(() =>
      expect(activateSkillMock).toHaveBeenCalledWith(
        'p1',
        'claude:diseno',
        'h1',
        [],
        false,
      ),
    );
    await waitFor(() => expect(implementar).toBeEnabled());
    expect(implementar).not.toBeChecked();
    expect(
      within(card).getByText(
        'Sin función: solo la usan los agentes que la elijan.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('ignora respuestas tardías de otra skill y de otro proyecto', async () => {
    const user = userEvent.setup();
    const a = active({
      id: 'claude:a',
      name: 'A',
      roles: ['implementer', 'drafter'],
    });
    const b = active({
      id: 'claude:b',
      name: 'B',
      roles: ['implementer', 'drafter'],
    });
    projectSkillsMock.mockResolvedValue({
      available: [info({ id: a.id, name: 'A' }), info({ id: b.id, name: 'B' })],
      active: [a, b],
    });
    const pendingA = deferred<ProjectSkill[]>();
    const pendingB = deferred<ProjectSkill[]>();
    activateSkillMock.mockReturnValueOnce(pendingA.promise);
    activateSkillMock.mockReturnValueOnce(pendingB.promise);

    const view = renderSkills();
    const cardA = await screen.findByRole('article', { name: 'A' });
    const cardB = cardOf('B');
    const implementarA = within(cardA).getByRole('checkbox', {
      name: 'Implementar',
    });
    const implementarB = within(cardB).getByRole('checkbox', {
      name: 'Implementar',
    });

    await user.click(implementarA);
    await user.click(implementarB);
    await svelteAct(async () => {
      pendingB.resolve([{ ...b, roles: ['drafter'] }, a]);
    });
    await waitFor(() => expect(implementarB).toBeEnabled());
    await svelteAct(async () => {
      pendingA.resolve([{ ...a, roles: ['drafter'] }, b]);
    });
    await waitFor(() => expect(implementarA).toBeEnabled());
    expect(implementarB).not.toBeChecked();
    expect(implementarA).not.toBeChecked();

    const otro = makeProject({ id: 'p2', name: 'Blog' });
    const pendingProyecto = deferred<ProjectSkill[]>();
    activateSkillMock.mockReset().mockReturnValueOnce(pendingProyecto.promise);
    const otra = active({
      id: 'claude:p2',
      name: 'Otra',
      roles: ['implementer', 'drafter'],
    });
    projectSkillsMock.mockImplementation((id: string) =>
      Promise.resolve(
        id === 'p2'
          ? {
              available: [info({ id: 'claude:p2', name: 'Otra' })],
              active: [otra],
            }
          : {
              available: [info({ id: a.id, name: 'A' }), info({ id: b.id, name: 'B' })],
              active: [a, b],
            },
      ),
    );
    await view.rerender({
      project: otro,
    });
    const cardOtra = await screen.findByRole('article', { name: 'Otra' });
    const roleOtra = within(cardOtra).getByRole('checkbox', {
      name: 'Implementar',
    });
    await user.click(roleOtra);
    await view.rerender({ project });
    await screen.findByRole('article', { name: 'A' });
    await svelteAct(async () => {
      pendingProyecto.resolve([{ ...otra, roles: ['drafter'] }]);
    });
    expect(screen.queryByText('Otra')).not.toBeInTheDocument();
    expect(projectSkillsMock).toHaveBeenLastCalledWith('p1');
  });

  it('quita una skill activa y la devuelve a disponibles', async () => {
    const user = userEvent.setup();
    const act = active({ id: 'claude:quitar', name: 'Quitar' });
    const inf = info({ id: act.id, name: 'Quitar' });
    projectSkillsMock.mockResolvedValue({
      available: [inf],
      active: [act],
    });
    const pending = deferred<ProjectSkill[]>();
    deactivateSkillMock.mockReturnValue(pending.promise);

    renderSkills();
    const card = await screen.findByRole('article', { name: 'Quitar' });
    const button = within(card).getByRole('button', { name: 'Quitar' });
    await user.click(button);
    expect(button).toBeDisabled();
    expect(deactivateSkillMock).toHaveBeenCalledWith('p1', 'claude:quitar');

    await svelteAct(async () => {
      pending.resolve([]);
    });
    expect(
      await screen.findByRole('button', { name: 'Ver y activar' }),
    ).toBeInTheDocument();
  });
});

describe('ProjectSkills: skills propias', () => {
  it('crea una skill, conserva lo escrito al fallar y pinta los errores de fields', async () => {
    const user = userEvent.setup();
    const nueva = info({
      id: 'own:nueva',
      name: 'Skill nueva',
      description: 'Para el equipo',
      origin: { kind: 'own', label: 'Tuya' },
    });
    projectSkillsMock
      .mockResolvedValueOnce({ available: [], active: [] })
      .mockResolvedValue({ available: [nueva], active: [] });
    saveOwnSkillMock
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'Revisa los campos.',
        fields: {
          name: 'Falta el nombre.',
          instructions: 'Escribe las instrucciones.',
        },
      })
      .mockResolvedValueOnce('own:nueva');

    renderSkills();
    await screen.findByRole('heading', { level: 1, name: 'Skills de Tienda' });
    await user.click(screen.getByRole('button', { name: 'Crear skill' }));

    const nombre = screen.getByLabelText('Nombre');
    const descripcion = screen.getByLabelText('Descripción');
    const instrucciones = screen.getByLabelText('Instrucciones');
    await user.type(nombre, 'Skill nueva');
    await user.type(descripcion, 'Para el equipo');
    await user.type(instrucciones, 'Haz esto.');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los campos.',
    );
    expect(screen.getByText('Falta el nombre.')).toBeInTheDocument();
    expect(screen.getByText('Escribe las instrucciones.')).toBeInTheDocument();
    expect(nombre).toHaveValue('Skill nueva');
    expect(descripcion).toHaveValue('Para el equipo');
    expect(instrucciones).toHaveValue('Haz esto.');
    expect(saveOwnSkillMock).toHaveBeenCalledWith(
      null,
      'Skill nueva',
      'Para el equipo',
      'Haz esto.',
    );

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() =>
      expect(saveOwnSkillMock).toHaveBeenLastCalledWith(
        null,
        'Skill nueva',
        'Para el equipo',
        'Haz esto.',
      ),
    );
    expect(await screen.findByText('Skill nueva')).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Guardar' }),
    ).not.toBeInTheDocument();
  });

  it('edita una skill propia con su contenido actual', async () => {
    const user = userEvent.setup();
    const mia = info({
      id: 'own:mia',
      name: 'Mía',
      description: 'Vieja',
      origin: { kind: 'own', label: 'Tuya' },
    });
    projectSkillsMock.mockResolvedValue({ available: [mia], active: [] });
    readSkillMock.mockResolvedValue(
      snapshot({
        name: 'Mía',
        description: 'Vieja',
        instructions: 'Instrucciones originales',
      }),
    );
    saveOwnSkillMock.mockResolvedValue('own:mia');

    renderSkills();
    const item = (await screen.findByText('Mía')).closest('li')!;
    await user.click(within(item).getByRole('button', { name: 'Editar' }));
    expect(await screen.findByDisplayValue('Instrucciones originales')).toBeInTheDocument();
    expect(readSkillMock).toHaveBeenCalledWith('p1', 'own:mia', 'available');

    await user.clear(screen.getByLabelText('Nombre'));
    await user.type(screen.getByLabelText('Nombre'), 'Mía nueva');
    await user.clear(screen.getByLabelText('Instrucciones'));
    await user.type(screen.getByLabelText('Instrucciones'), 'Otras instrucciones');
    await user.click(screen.getByRole('button', { name: 'Guardar' }));

    await waitFor(() =>
      expect(saveOwnSkillMock).toHaveBeenCalledWith(
        'own:mia',
        'Mía nueva',
        'Vieja',
        'Otras instrucciones',
      ),
    );
  });

  it('borra una skill propia con confirmación y muestra el error si falla', async () => {
    const user = userEvent.setup();
    const mia = info({
      id: 'own:mia',
      name: 'Mía',
      origin: { kind: 'own', label: 'Tuya' },
    });
    projectSkillsMock
      .mockResolvedValueOnce({ available: [mia], active: [] })
      .mockResolvedValue({ available: [], active: [] });
    deleteOwnSkillMock
      .mockRejectedValueOnce({ code: 'other', message: 'No se pudo borrar.' })
      .mockResolvedValueOnce(undefined);

    renderSkills();
    const item = (await screen.findByText('Mía')).closest('li')!;
    await user.click(within(item).getByRole('button', { name: 'Borrar' }));
    let dialog = screen.getByRole('dialog', { name: '¿Borrar la skill «Mía»?' });
    await user.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(deleteOwnSkillMock).not.toHaveBeenCalled();

    await user.click(within(item).getByRole('button', { name: 'Borrar' }));
    dialog = screen.getByRole('dialog', { name: '¿Borrar la skill «Mía»?' });
    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'No se pudo borrar.',
    );
    expect(deleteOwnSkillMock).toHaveBeenCalledWith('own:mia');
    expect(dialog).toBeInTheDocument();

    await user.click(within(dialog).getByRole('button', { name: 'Borrar' }));
    await waitFor(() =>
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument(),
    );
    expect(screen.queryByText('Mía')).not.toBeInTheDocument();
  });

  it('importa una carpeta y muestra los errores del backend', async () => {
    const user = userEvent.setup();
    const importada = info({
      id: 'own:importada',
      name: 'Importada',
      origin: { kind: 'own', label: 'Tuya' },
    });
    projectSkillsMock
      .mockResolvedValueOnce({ available: [], active: [] })
      .mockResolvedValue({ available: [importada], active: [] });
    pickFolderMock
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce('/tmp/mala')
      .mockResolvedValueOnce('/tmp/buena');
    importSkillMock
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'La carpeta no contiene un archivo SKILL.md.',
      })
      .mockResolvedValueOnce('own:importada');

    renderSkills();
    const button = await screen.findByRole('button', {
      name: 'Importar carpeta',
    });
    await user.click(button);
    expect(importSkillMock).not.toHaveBeenCalled();

    await user.click(button);
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'La carpeta no contiene un archivo SKILL.md.',
    );

    await user.click(button);
    expect(importSkillMock).toHaveBeenLastCalledWith('/tmp/buena');
    expect(await screen.findByText('Importada')).toBeInTheDocument();
  });
});

describe('ProjectSkills: detalle', () => {
  it('muestra origen, ubicación, tamaño, avisos, contenido como texto y documentos plegados', async () => {
    const user = userEvent.setup();
    const skill = info({
      id: 'repo:guia',
      name: 'Guía',
      description: 'Guía del repositorio',
      origin: { kind: 'repository', label: 'Repositorio' },
      location: '/repo/.claude/skills/guia',
      hash: 'h1',
      instructionsChars: 40,
      documentsChars: 12,
      documents: ['guia.md'],
      warnings: ['commands', 'tools', 'files'],
      omittedCount: 3,
    });
    projectSkillsMock.mockResolvedValue({ available: [skill], active: [] });
    readSkillMock.mockResolvedValue(
      snapshot({
        name: 'Guía',
        description: 'Guía del repositorio',
        instructions: '<script>alert("x")</script>\nUsa el diseño',
        documents: [{ path: 'guia.md', text: '<b>Texto</b>' }],
      }),
    );
    activateSkillMock.mockResolvedValue([
      active({
        id: 'repo:guia',
        name: 'Guía',
        roles: ['implementer'],
      }),
    ]);

    renderSkills();
    await user.click(
      await screen.findByRole('button', { name: 'Ver y activar' }),
    );

    expect(
      await screen.findByRole('heading', { level: 2, name: 'Guía' }),
    ).toBeInTheDocument();
    expect(readSkillMock).toHaveBeenCalledWith('p1', 'repo:guia', 'available');
    expect(screen.getByText('Repositorio')).toBeInTheDocument();
    expect(screen.getByText('/repo/.claude/skills/guia')).toBeInTheDocument();
    expect(screen.getByText(/caracteres de instrucciones/)).toHaveTextContent(
      '40 caracteres de instrucciones y 12 de documentos',
    );

    const content = document.querySelector('.skill-instructions')!;
    expect(content.textContent).toBe(
      '<script>alert("x")</script>\nUsa el diseño',
    );
    expect(content.querySelector('script')).toBeNull();

    const details = screen.getByText('guia.md').closest('details')!;
    expect(details).not.toHaveAttribute('open');
    expect(details.textContent).toContain('<b>Texto</b>');
    expect(details.querySelector('b')).toBeNull();

    expect(
      screen.getByText(
        'Pide ejecutar comandos. Los agentes no tienen terminal: esa parte no funcionará.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Pide herramientas propias. No se le darán.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('3 archivos no se entregan (scripts, imágenes u otros).'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de activarla.',
      ),
    ).toBeInTheDocument();

    expect(screen.getByRole('checkbox', { name: 'Implementar' })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'Redactar' })).not.toBeChecked();
    expect(screen.getByRole('checkbox', { name: 'Revisar' })).not.toBeChecked();
    expect(
      screen.getByRole('checkbox', { name: 'Incluir sus documentos' }),
    ).not.toBeChecked();

    await user.click(screen.getByRole('button', { name: 'Activar' }));
    await waitFor(() =>
      expect(activateSkillMock).toHaveBeenCalledWith(
        'p1',
        'repo:guia',
        'h1',
        ['implementer'],
        false,
      ),
    );
    expect(
      await screen.findByRole('article', { name: 'Guía' }),
    ).toBeInTheDocument();
  });

  it('permite activar sin ninguna función y lo explica', async () => {
    const user = userEvent.setup();
    const skill = info({ id: 'claude:uno', name: 'Uno' });
    projectSkillsMock.mockResolvedValue({ available: [skill], active: [] });
    readSkillMock.mockResolvedValue(snapshot({ name: 'Uno' }));
    activateSkillMock.mockResolvedValue([
      active({ id: 'claude:uno', name: 'Uno', roles: [] }),
    ]);
    renderSkills();
    await user.click(
      await screen.findByRole('button', { name: 'Ver y activar' }),
    );
    await screen.findByRole('heading', { level: 2, name: 'Uno' });

    await user.click(screen.getByRole('checkbox', { name: 'Implementar' }));
    expect(
      await screen.findByText(
        'Sin función: solo la usan los agentes que la elijan.',
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Activar' }));
    await waitFor(() =>
      expect(activateSkillMock).toHaveBeenCalledWith(
        'p1',
        'claude:uno',
        'h1',
        [],
        false,
      ),
    );
  });

  it('con el error stale muestra el mensaje y permite volver a cargar el detalle', async () => {
    const user = userEvent.setup();
    const skill = info({ id: 'claude:guia', name: 'Guía', hash: 'h1' });
    const actualizada = info({
      id: 'claude:guia',
      name: 'Guía nueva',
      hash: 'h2',
    });
    projectSkillsMock
      .mockResolvedValueOnce({ available: [skill], active: [] })
      .mockResolvedValue({ available: [actualizada], active: [] });
    readSkillMock
      .mockResolvedValueOnce(snapshot({ name: 'Guía', instructions: 'Vieja' }))
      .mockResolvedValueOnce(
        snapshot({ name: 'Guía nueva', instructions: 'Nueva' }),
      );
    activateSkillMock
      .mockRejectedValueOnce({
        code: 'stale',
        message: 'La skill ha cambiado mientras la mirablas. Vuelve a abrirla.',
      })
      .mockResolvedValueOnce([
        active({ id: 'claude:guia', name: 'Guía nueva', hash: 'h2' }),
      ]);

    renderSkills();
    await user.click(
      await screen.findByRole('button', { name: 'Ver y activar' }),
    );
    await screen.findByRole('heading', { level: 2, name: 'Guía' });
    await user.click(screen.getByRole('button', { name: 'Activar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'La skill ha cambiado mientras la mirablas. Vuelve a abrirla.',
    );
    await user.click(screen.getByRole('button', { name: 'Volver a cargar' }));

    expect(
      await screen.findByRole('heading', { level: 2, name: 'Guía nueva' }),
    ).toBeInTheDocument();
    expect(projectSkillsMock).toHaveBeenCalledTimes(2);
    expect(readSkillMock).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Activar' }));
    await waitFor(() =>
      expect(activateSkillMock).toHaveBeenLastCalledWith(
        'p1',
        'claude:guia',
        'h2',
        ['implementer'],
        false,
      ),
    );
  });

  it('no deja incluir documentos demasiado grandes', async () => {
    const user = userEvent.setup();
    const skill = info({
      id: 'claude:grande',
      name: 'Grande',
      documents: ['enorme.md'],
      documentsChars: 250000,
      documentsTooLarge: true,
    });
    projectSkillsMock.mockResolvedValue({ available: [skill], active: [] });
    readSkillMock.mockResolvedValue(
      snapshot({ name: 'Grande', documents: [{ path: 'enorme.md', text: 'x' }] }),
    );
    renderSkills();
    await user.click(
      await screen.findByRole('button', { name: 'Ver y activar' }),
    );
    await screen.findByRole('heading', { level: 2, name: 'Grande' });

    expect(
      screen.getByRole('checkbox', { name: 'Incluir sus documentos' }),
    ).toBeDisabled();
    expect(
      screen.getByText(
        'Los documentos de esta skill ocupan demasiado para incluirlos.',
      ),
    ).toBeInTheDocument();
  });
});

describe('ProjectSkills: errores de carga', () => {
  it('muestra el error al cargar y permite reintentar', async () => {
    const user = userEvent.setup();
    projectSkillsMock
      .mockRejectedValueOnce({ code: 'other', message: 'Sin lectura.' })
      .mockResolvedValue({ available: [], active: [] });
    renderSkills();

    expect(await screen.findByRole('alert')).toHaveTextContent('Sin lectura.');
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(
      await screen.findByText('No hay skills activas.'),
    ).toBeInTheDocument();
  });
});
