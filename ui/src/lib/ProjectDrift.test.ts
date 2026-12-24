import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ProjectDrift from './ProjectDrift.svelte';
import {
  getRequestDepthDraft,
  getRequestDraft,
  getRequestKindDraft,
  setRequestDepthDraft,
  setRequestDraft,
  setRequestKindDraft,
} from './drafts';
import { makeProject } from '../test/fixtures';
import type {
  CallRecord,
  CapabilityDrift,
  Difference,
  DriftReport,
  DriftState,
} from './api';

const { stateMock, startMock, cancelMock } = vi.hoisted(() => ({
  stateMock: vi.fn(),
  startMock: vi.fn(),
  cancelMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    driftState: stateMock,
    startDrift: startMock,
    cancelDrift: cancelMock,
  };
});

const project = makeProject({ id: 'p1', name: 'Tienda' });

function difference(overrides: Partial<Difference> = {}): Difference {
  return {
    requirement: 'Envío gratis',
    kind: 'deviation',
    priority: 'high',
    summary: 'Dice 50 euros y el código usa 60.',
    evidence: [{ path: 'src/envio.ts', quote: '<b>const LIMITE = 60;</b>' }],
    action: 'code',
    ...overrides,
  };
}

function capability(
  name: string,
  overrides: Partial<CapabilityDrift> = {},
): CapabilityDrift {
  return {
    name,
    requirements: 2,
    error: null,
    differences: [],
    ...overrides,
  };
}

function call(overrides: Partial<CallRecord['usage']> = {}): CallRecord {
  return {
    role: 'reviewer',
    choice: { cli: 'claude', model: 'claude-opus-5-6' },
    usage: {
      costUsd: 0.5,
      inputTokens: 1000,
      outputTokens: 200,
      ...overrides,
    },
    durationMs: 1000,
    ok: true,
  };
}

function report(
  capabilities: CapabilityDrift[],
  calls: CallRecord[] = [],
): DriftReport {
  return {
    createdAt: new Date().toISOString(),
    branch: 'main',
    commit: '0123456789abcdef',
    choice: { cli: 'claude', model: 'claude-opus-5-6' },
    capabilities,
    calls,
  };
}

function state(overrides: Partial<DriftState> = {}): DriftState {
  return {
    working: false,
    done: 0,
    total: 0,
    report: null,
    stale: false,
    lastError: null,
    ...overrides,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  localStorage.clear();
  stateMock.mockReset();
  startMock.mockReset().mockResolvedValue(undefined);
  cancelMock.mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

async function renderReport(
  capabilities: CapabilityDrift[],
  extra: Partial<DriftState> = {},
  calls: CallRecord[] = [],
) {
  stateMock.mockResolvedValue(
    state({ report: report(capabilities, calls), ...extra }),
  );
  const onPrepared = vi.fn();
  const view = render(ProjectDrift, { project, onPrepared });
  await screen.findByText(/^Comprobado hace/);
  return { ...view, onPrepared };
}

describe('ProjectDrift', () => {
  it('sin informe explica la comprobación y permite volver', async () => {
    const user = userEvent.setup();
    stateMock.mockResolvedValue(state());
    const onBack = vi.fn();
    render(ProjectDrift, { project, onBack });

    expect(
      await screen.findByText('Todavía no se ha comprobado.'),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('heading', {
        level: 1,
        name: 'Especificaciones de Tienda',
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/con el código de la rama\s+main\. Un agente lee/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Usa el modelo que revisa \(claude-opus-5-6, Claude\)\. Gasta bastante cuota: una llamada por capacidad, y cada una recorre el proyecto\./,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Comprobar' }),
    ).toBeInTheDocument();
    expect(stateMock).toHaveBeenCalledWith('p1');

    await user.click(screen.getByRole('button', { name: 'Volver a Tienda' }));
    expect(onBack).toHaveBeenCalled();
  });

  it('muestra el progreso, consulta cada 2 s y para al terminar', async () => {
    vi.useFakeTimers();
    stateMock.mockResolvedValueOnce(state());
    stateMock.mockResolvedValueOnce(state({ working: true }));
    stateMock.mockResolvedValueOnce(
      state({ working: true, done: 1, total: 3 }),
    );
    stateMock.mockResolvedValue(
      state({ report: report([capability('cesta')]) }),
    );
    const user = userEvent.setup({
      advanceTimers: (ms) => vi.advanceTimersByTime(ms),
    });
    render(ProjectDrift, { project });
    await advance(0);

    await user.click(screen.getByRole('button', { name: 'Comprobar' }));
    await advance(0);
    expect(startMock).toHaveBeenCalledWith('p1');
    expect(screen.getByRole('status')).toHaveTextContent('Comprobando…');
    expect(screen.getByRole('button', { name: 'Cancelar' })).toHaveFocus();

    await advance(2000);
    expect(screen.getByRole('status')).toHaveTextContent(
      'Comprobando… 1 de 3',
    );

    await advance(2000);
    expect(screen.getByText('Todo coincide.')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Comprobar otra vez' }),
    ).toBeInTheDocument();
    await advance(10_000);
    expect(stateMock).toHaveBeenCalledTimes(4);
  });

  it('cancela la comprobación y conserva el informe anterior', async () => {
    const user = userEvent.setup();
    const previous = report([capability('cesta')]);
    stateMock.mockResolvedValueOnce(
      state({ working: true, done: 0, total: 2, report: previous }),
    );
    stateMock.mockResolvedValue(state({ report: previous }));
    render(ProjectDrift, { project });

    await user.click(
      await screen.findByRole('button', { name: 'Cancelar' }),
    );

    expect(cancelMock).toHaveBeenCalledWith('p1');
    expect(
      await screen.findByRole('button', { name: 'Comprobar otra vez' }),
    ).toHaveFocus();
    expect(screen.getByText('Todo coincide.')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('deja de consultar al cerrar la pantalla y descarta la respuesta tardía', async () => {
    vi.useFakeTimers();
    stateMock.mockResolvedValueOnce(state({ working: true }));
    const late = deferred<DriftState>();
    stateMock.mockReturnValueOnce(late.promise);
    const view = render(ProjectDrift, { project });
    await advance(0);
    await advance(2000);
    view.unmount();
    late.resolve(state({ working: true }));
    await advance(10_000);

    expect(stateMock).toHaveBeenCalledTimes(2);
  });

  it('descarta la respuesta del proyecto anterior', async () => {
    const late = deferred<DriftState>();
    stateMock.mockReturnValueOnce(late.promise);
    stateMock.mockResolvedValue(state());
    const view = render(ProjectDrift, { project });
    await view.rerender({
      project: makeProject({ id: 'p2', name: 'Blog' }),
    });
    await screen.findByText('Todavía no se ha comprobado.');
    await act(async () => {
      late.resolve(state({ lastError: 'Del otro proyecto' }));
    });

    expect(screen.queryByText('Del otro proyecto')).not.toBeInTheDocument();
  });

  it('muestra el commit, el aviso de caducado y el gasto', async () => {
    await renderReport([capability('cesta')], { stale: true }, [
      call(),
      call({ costUsd: null, inputTokens: null, outputTokens: null }),
    ]);

    expect(screen.getByText('0123456')).toBeInTheDocument();
    expect(
      screen.getByText('La rama ha cambiado desde entonces.'),
    ).toBeInTheDocument();
    expect(screen.getByText(/^Gasto de la comprobación:/)).toHaveTextContent(
      'Gasto de la comprobación: 2 llamadas · tokens de entrada: 1.000 y 1 llamada sin informar · tokens de salida: 200 y 1 llamada sin informar · coste: 0,50 USD y 1 llamada sin informar',
    );
  });

  it.each<[string, CapabilityDrift[]]>([
    [
      '3 diferencias en 2 de las 3 capacidades comprobadas.',
      [
        capability('a', { differences: [difference(), difference()] }),
        capability('b', { differences: [difference()] }),
        capability('c'),
        capability('d', { error: 'x' }),
        capability('e', { requirements: 0 }),
      ],
    ],
    [
      '1 diferencia en 1 de las 2 capacidades comprobadas.',
      [capability('a', { differences: [difference()] }), capability('b')],
    ],
    [
      '1 diferencia en la única capacidad comprobada.',
      [capability('a', { differences: [difference()] })],
    ],
    ['Todo coincide.', [capability('a'), capability('b')]],
    [
      'Sin diferencias en las 2 capacidades comprobadas; 2 no se han podido comprobar.',
      [
        capability('a'),
        capability('b'),
        capability('c', { error: 'x' }),
        capability('d', { error: 'x' }),
      ],
    ],
    [
      'Sin diferencias en la única capacidad comprobada; 1 no se ha podido comprobar.',
      [capability('a'), capability('b', { error: 'x' })],
    ],
    [
      'No hay requisitos que comprobar.',
      [capability('a', { requirements: 0 })],
    ],
  ])('resume «%s»', async (sentence, capabilities) => {
    await renderReport(capabilities);
    expect(screen.getByText(sentence)).toBeInTheDocument();
  });

  it('lista las diferencias por prioridad, como texto, y el resto aparte', async () => {
    await renderReport([
      capability('cesta', {
        differences: [
          difference({
            requirement: 'Baja primero',
            priority: 'low',
            kind: 'missing',
            evidence: [],
          }),
          difference({ requirement: 'Alta después' }),
        ],
      }),
      capability('pagos', { error: 'Sin sesión: entra en Claude.' }),
      capability('stock'),
      capability('envios'),
      capability('notas', { requirements: 0 }),
    ]);

    const block = screen.getByRole('region', { name: 'cesta' });
    const items = within(block).getAllByRole('listitem');
    expect(items[0]).toHaveTextContent('Alta');
    expect(items[0]).toHaveTextContent('Alta después');
    expect(items[0]).toHaveTextContent('El código hace otra cosa');
    expect(items[1]).toHaveTextContent('Baja');
    expect(items[1]).toHaveTextContent('Falta en el código');
    expect(within(items[0]).getByText('Ver en el código')).toBeInTheDocument();
    expect(
      within(items[0]).getByText('<b>const LIMITE = 60;</b>'),
    ).toBeInTheDocument();
    expect(
      within(items[1]).queryByText('Ver en el código'),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('region', { name: 'No se han podido comprobar' }),
    ).toHaveTextContent('pagos: Sin sesión: entra en Claude.');
    expect(screen.getByText('Coinciden: stock, envios')).toBeInTheDocument();
    expect(screen.getByText('Sin requisitos: notas')).toBeInTheDocument();
  });

  it('pone primero la acción recomendada', async () => {
    await renderReport([
      capability('cesta', {
        differences: [difference({ action: 'spec' })],
      }),
    ]);

    const buttons = within(
      screen.getByRole('region', { name: 'cesta' }),
    ).getAllByRole('button');
    expect(buttons.map((button) => button.textContent?.trim())).toEqual([
      'Corregir la especificación (recomendado)',
      'Corregir el código',
    ]);
  });

  it('recuerda que sin diferencias no hay garantía', async () => {
    await renderReport([capability('cesta')]);
    expect(
      screen.getByText('No es una garantía: los tests siguen siendo la prueba.'),
    ).toBeInTheDocument();
  });

  it.each([
    [
      'deviation' as const,
      'Corregir el código (recomendado)',
      'bug',
      'El código no cumple el requisito «Envío gratis» de la especificación «cesta»: Dice 50 euros y el código usa 60. Corrige el código para que lo cumpla.',
    ],
    [
      'missing' as const,
      'Corregir el código (recomendado)',
      'change',
      'El código no cumple el requisito «Envío gratis» de la especificación «cesta»: Dice 50 euros y el código usa 60. Corrige el código para que lo cumpla.',
    ],
    [
      'deviation' as const,
      'Corregir la especificación',
      'change',
      'El requisito «Envío gratis» de la especificación «cesta» no describe lo que hace el código: Dice 50 euros y el código usa 60. Corrige la especificación sin cambiar el comportamiento del código.',
    ],
  ])('prepara la petición (%s, %s)', async (kind, button, expected, text) => {
    const user = userEvent.setup();
    setRequestKindDraft('p1', 'bug');
    setRequestDepthDraft('p1', 'full');
    setRequestDraft('p1', '   ');
    const { onPrepared } = await renderReport([
      capability('cesta', { differences: [difference({ kind })] }),
    ]);

    await user.click(screen.getByRole('button', { name: button }));

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(getRequestDraft('p1')).toBe(text);
    expect(getRequestKindDraft('p1')).toBe(expected);
    expect(getRequestDepthDraft('p1')).toBe('quick');
    expect(onPrepared).toHaveBeenCalledTimes(1);
    expect(startMock).not.toHaveBeenCalled();
  });

  it('pide confirmación antes de reemplazar un borrador y cancelar no cambia nada', async () => {
    const user = userEvent.setup();
    setRequestDraft('p1', 'Mi petición a medias');
    setRequestKindDraft('p1', 'change');
    setRequestDepthDraft('p1', 'full');
    const { onPrepared } = await renderReport([
      capability('cesta', { differences: [difference()] }),
    ]);
    const prepare = screen.getByRole('button', {
      name: 'Corregir el código (recomendado)',
    });

    await user.click(prepare);
    await user.click(
      within(screen.getByRole('dialog')).getByRole('button', {
        name: 'Cancelar',
      }),
    );

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(getRequestDraft('p1')).toBe('Mi petición a medias');
    expect(getRequestKindDraft('p1')).toBe('change');
    expect(getRequestDepthDraft('p1')).toBe('full');
    expect(onPrepared).not.toHaveBeenCalled();
    expect(prepare).toHaveFocus();

    await user.click(prepare);
    await user.click(
      within(screen.getByRole('dialog')).getByRole('button', {
        name: 'Reemplazar',
      }),
    );

    expect(getRequestDraft('p1')).toMatch(/^El código no cumple/);
    expect(getRequestKindDraft('p1')).toBe('bug');
    expect(getRequestDepthDraft('p1')).toBe('quick');
    expect(onPrepared).toHaveBeenCalledTimes(1);
  });

  it('muestra por qué no se pudo empezar', async () => {
    const user = userEvent.setup();
    stateMock.mockResolvedValue(state());
    startMock.mockRejectedValue({
      code: 'busy',
      message:
        'Ya se están comprobando las especificaciones de este proyecto.',
    });
    render(ProjectDrift, { project });

    await user.click(
      await screen.findByRole('button', { name: 'Comprobar' }),
    );

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Ya se están comprobando las especificaciones de este proyecto.',
    );
    expect(screen.getByRole('button', { name: 'Comprobar' })).toBeEnabled();
  });

  it('muestra el último error de la comprobación tal cual', async () => {
    stateMock.mockResolvedValue(
      state({
        lastError:
          'Este proyecto todavía no tiene especificaciones. Se crean al entregar cambios.',
      }),
    );
    render(ProjectDrift, { project });

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Este proyecto todavía no tiene especificaciones. Se crean al entregar cambios.',
    );
    expect(
      screen.queryByText('Todavía no se ha comprobado.'),
    ).not.toBeInTheDocument();
  });

  it('permite reintentar si no se puede leer el estado', async () => {
    const user = userEvent.setup();
    stateMock.mockRejectedValueOnce({ code: 'other', message: 'Sin lectura.' });
    stateMock.mockResolvedValue(state());
    render(ProjectDrift, { project });

    await user.click(
      await screen.findByRole('button', { name: 'Reintentar' }),
    );

    expect(
      await screen.findByText('Todavía no se ha comprobado.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });
});
