import { beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ResultDecision from './ResultDecision.svelte';
import { getRunDraft, setRunDraft } from './drafts';
import { makeRun } from '../test/fixtures';
import type { ApprovalView, RunAgent } from './api';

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

function makeView(id = 'r1', tree = 'arbol-1'): ApprovalView {
  return {
    run: makeRun({ id, phase: { name: 'awaitingResult' } }),
    tree,
    documents: [],
    patch: null,
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe('ResultDecision', () => {
  it('muestra la barra, explica lo que hace aprobar y desactiva mientras envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onApprove = vi.fn().mockReturnValue(pending.promise);
    render(ResultDecision, {
      view: makeView(),
      onApprove,
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByText('¿Lo entregamos?')).toBeInTheDocument();
    expect(
      screen.getByText(
        'Se crea la rama harness/r1 en tu repositorio. Sin push ni merge.',
      ),
    ).toBeInTheDocument();
    const approve = screen.getByRole('button', { name: 'Crear la rama' });
    const request = screen.getByRole('button', { name: 'Pedir cambios' });
    expect(approve).toHaveClass('turn');

    await user.click(approve);
    expect(onApprove).toHaveBeenCalledTimes(1);
    expect(approve).toBeDisabled();
    expect(request).toBeDisabled();
    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(approve).not.toBeDisabled());
  });

  it('abre el formulario con las dos opciones, la ayuda y el foco en el comentario', async () => {
    const user = userEvent.setup();
    render(ResultDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para ajustar el código');
    await waitFor(() => expect(textarea).toHaveFocus());
    const codeOption = screen.getByRole('radio', { name: 'Ajustar el código' });
    const specOption = screen.getByRole('radio', {
      name: /Cambiar lo especificado/,
    });
    expect(codeOption).toBeChecked();
    expect(specOption).not.toBeChecked();
    expect(
      screen.getByText('Vuelve a la propuesta y tendrás que aprobarla otra vez.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Crear la rama' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeInTheDocument();
  });

  it('conserva los dos borradores por ejecución y por tipo, y los limpia al enviar', async () => {
    const user = userEvent.setup();
    const view = makeView();
    const onRequestChanges = vi.fn().mockResolvedValue(false);
    const first = render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const codeField = screen.getByLabelText('Comentario para ajustar el código');
    await user.type(codeField, 'Mejora el nombre');
    expect(getRunDraft('r1', 'comment:adjustCode')).toBe('Mejora el nombre');

    await user.click(
      screen.getByRole('radio', { name: /Cambiar lo especificado/ }),
    );
    const specField = screen.getByLabelText(
      'Comentario para cambiar lo especificado',
    );
    expect(specField).toHaveValue('');
    await user.type(specField, 'Cambia el alcance');
    expect(getRunDraft('r1', 'comment:changeSpec')).toBe('Cambia el alcance');

    await user.click(screen.getByRole('radio', { name: 'Ajustar el código' }));
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');

    const send = screen.getByRole('button', { name: 'Enviar' });
    await user.click(send);
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith('code', 'Mejora el nombre'),
    );
    expect(getRunDraft('r1', 'comment:adjustCode')).toBe('Mejora el nombre');
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    const opener = screen.getByRole('button', {
      name: 'Seguir con tu comentario',
    });
    await waitFor(() => expect(opener).toHaveFocus());
    first.unmount();

    const successMock = vi.fn().mockResolvedValue(true);
    const second = render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: successMock,
    });
    await user.click(
      screen.getByRole('button', { name: 'Seguir con tu comentario' }),
    );
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');
    await user.click(
      screen.getByRole('radio', { name: /Cambiar lo especificado/ }),
    );
    expect(
      screen.getByLabelText('Comentario para cambiar lo especificado'),
    ).toHaveValue('Cambia el alcance');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(successMock).toHaveBeenCalledWith('spec', 'Cambia el alcance'),
    );
    await waitFor(() =>
      expect(getRunDraft('r1', 'comment:changeSpec')).toBe(''),
    );
    expect(getRunDraft('r1', 'comment:adjustCode')).toBe('Mejora el nombre');
    second.unmount();

    render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await user.click(
      screen.getByRole('button', { name: 'Seguir con tu comentario' }),
    );
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');
  });

  it('no envía comentarios en blanco en ninguna opción', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(ResultDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      '   ',
    );
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeDisabled();
    await user.click(
      screen.getByRole('radio', { name: /Cambiar lo especificado/ }),
    );
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).not.toHaveBeenCalled();
  });

  it('al tener éxito borra el borrador enviado aunque cambie la vista a otra ejecución', async () => {
    const user = userEvent.setup();
    const viewA = makeView('r1');
    const viewB = makeView('r2');
    const pending = deferred<boolean>();
    const onRequestChanges = vi.fn().mockReturnValue(pending.promise);
    const rendered = render(ResultDecision, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Código de A',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith('code', 'Código de A');
    setRunDraft('r2', 'comment:adjustCode', 'Código de B');

    await rendered.rerender({
      view: viewB,
      onApprove: vi.fn(),
      onRequestChanges,
    });
    expect(
      screen.getByRole('button', { name: 'Seguir con tu comentario' }),
    ).toBeInTheDocument();

    pending.resolve(true);
    await flushMicrotasks();
    expect(getRunDraft('r1', 'comment:adjustCode')).toBe('');
    expect(getRunDraft('r2', 'comment:adjustCode')).toBe('Código de B');
  });

  it('envía con Cmd+Intro', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(ResultDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para ajustar el código');
    await user.type(textarea, 'Ajusta esto');
    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith('code', 'Ajusta esto'),
    );
  });
});

describe('ResultDecision: hallazgos marcados', () => {
  it('solo se ofrecen al ajustar el código', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.diffReviews = [
      {
        kind: 'diff',
        round: 1,
        summary: 'Resumen',
        findings: [
          { blocking: false, quote: 'cita', problem: 'problema', suggestion: 'sugerencia' },
        ],
      },
    ];
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(ResultDecision, { view, onApprove: vi.fn(), onRequestChanges });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.click(screen.getByRole('checkbox', { name: 'problema' }));
    await user.click(screen.getByRole('radio', { name: /Cambiar lo especificado/ }));
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeDisabled();

    await user.click(screen.getByRole('radio', { name: 'Ajustar el código' }));
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith(
      'code',
      'Corrige también estos hallazgos de la revisión:\n- Cita: «cita». Problema: problema Sugerencia: sugerencia',
    );
  });
});

describe('ResultDecision: hallazgos descartados', () => {
  const quote = 'El envío es gratis a partir de 50 €';
  const problemA = 'El requisito fija 50 € pero el código usa 40 €';
  const problemB = 'El requisito fija 50 € pero el código usa 30 €';
  const otherQuote = 'La factura incluye un recargo por gestión';
  const otherProblem = 'El recargo se cobra dos veces en la factura';

  function viewWithDiff(dismissedGroup = false) {
    const view = makeView();
    view.run.diffReviews = [
      {
        kind: 'comprehension',
        round: 1,
        summary: 'Comprensión',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemA,
            suggestion: 'haz A',
            ...(dismissedGroup ? { dismissed: true } : {}),
          },
          {
            blocking: false,
            quote: otherQuote,
            problem: otherProblem,
            suggestion: '',
          },
        ],
      },
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemB,
            suggestion: '',
            ...(dismissedGroup ? { dismissed: true } : {}),
          },
        ],
      },
    ];
    return view;
  }

  it('descarta un grupo de dos revisores desde Pedir cambios, envía sus dos parejas y conserva el comentario', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    const props = {
      onApprove: vi.fn(),
      onRequestChanges,
      onDismiss,
    };
    const rendered = render(ResultDecision, {
      view: viewWithDiff(),
      ...props,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Ajusta esto',
    );
    await user.click(
      screen.getByRole('checkbox', { name: new RegExp(otherProblem) }),
    );
    const dismissGroup = screen.getByRole('button', {
      name: `No es un problema: ${problemA}`,
    });
    await user.click(dismissGroup);

    expect(onDismiss).toHaveBeenCalledWith(
      [
        { quote, problem: problemA },
        { quote, problem: problemB },
      ],
      true,
    );
    expect(
      screen.getByRole('checkbox', { name: new RegExp(problemA) }),
    ).not.toBeChecked();

    await rendered.rerender({
      view: viewWithDiff(true),
      ...props,
    });
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta esto');
    expect(screen.queryByRole('checkbox', { name: new RegExp(problemA) })).toBeNull();
    expect(
      screen.getByRole('checkbox', { name: new RegExp(otherProblem) }),
    ).toBeChecked();
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    const message = onRequestChanges.mock.calls[0][1] as string;
    expect(message).toContain('Ajusta esto');
    expect(message).toContain(otherProblem);
    expect(message).not.toContain(problemA);
  });

  it('mantiene comentario y casillas al descartar y no vuelve a marcar al recuperar', async () => {
    const user = userEvent.setup();
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    const props = {
      onApprove: vi.fn(),
      onRequestChanges: vi.fn().mockResolvedValue(true),
      onDismiss,
    };
    const rendered = render(ResultDecision, {
      view: viewWithDiff(),
      ...props,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Ajusta esto',
    );
    await user.click(
      screen.getByRole('checkbox', { name: new RegExp(problemA) }),
    );
    await user.click(
      screen.getByRole('button', { name: `No es un problema: ${problemA}` }),
    );
    await rendered.rerender({ view: viewWithDiff(true), ...props });
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta esto');
    await rendered.rerender({ view: viewWithDiff(), ...props });
    expect(
      screen.getByRole('checkbox', { name: new RegExp(problemA) }),
    ).not.toBeChecked();
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Ajusta esto');
  });
});

describe('ResultDecision: hallazgos agrupados y agentes', () => {
  function runAgent(id: string, name: string): RunAgent {
    return {
      id,
      name,
      kind: 'reviewer',
      paths: [],
      stages: ['diff'],
      choice: null,
      skills: [],
      hash: `h-${id}`,
    };
  }

  const quote = 'El envío es gratis a partir de 50 €';
  const problem = 'problema compartido entre revisores';

  it('muestra quiénes coinciden, lo marca una vez y usa los agentes de la ejecución', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const view = makeView();
    view.run.agents = [
      runAgent('g1', 'Seguridad'),
      runAgent('g2', 'Rendimiento'),
    ];
    view.run.diffReviews = [
      {
        kind: 'custom',
        agent: 'g1',
        round: 1,
        summary: 'Seguridad',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: 'Revisa el límite',
          },
        ],
      },
      {
        kind: 'custom',
        agent: 'g2',
        round: 1,
        summary: 'Rendimiento',
        findings: [{ blocking: false, quote, problem, suggestion: '' }],
      },
    ];

    render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));

    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    expect(screen.getByText('(Seguridad y Rendimiento)')).toBeInTheDocument();
    await user.click(
      screen.getByRole('checkbox', { name: /problema compartido/ }),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));

    expect(onRequestChanges).toHaveBeenCalledTimes(1);
    expect(onRequestChanges.mock.calls[0][0]).toBe('code');
    const message = onRequestChanges.mock.calls[0][1] as string;
    expect(message.match(/- Cita:/g)).toHaveLength(1);
    expect(message).toContain(
      `- Cita: «${quote}». Problema: ${problem} Sugerencia: Revisa el límite`,
    );
  });

  it('un agente propio retirado no deja hallazgos viejos', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.agents = [];
    view.run.diffReviews = [
      {
        kind: 'custom',
        agent: 'g9',
        round: 1,
        summary: 'Revisión vieja',
        findings: [
          {
            blocking: true,
            quote,
            problem: 'problema viejo del agente retirado',
            suggestion: '',
          },
        ],
      },
      {
        kind: 'diff',
        round: 2,
        summary: 'Revisión actual',
        findings: [],
      },
    ];

    render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));

    expect(screen.queryByRole('checkbox')).not.toBeInTheDocument();
    expect(
      screen.queryByText(/problema viejo del agente retirado/),
    ).not.toBeInTheDocument();
  });
});

describe('ResultDecision: gasto al pedir cambios', () => {
  const calls = [
    {
      role: 'drafter' as const,
      choice: { cli: 'claude' as const, model: 'modelo' },
      usage: { costUsd: 1.03, inputTokens: null, outputTokens: null },
      durationMs: 1000,
      ok: true,
    },
    {
      role: 'reviewer' as const,
      choice: { cli: 'claude' as const, model: 'modelo' },
      usage: { costUsd: 2.17, inputTokens: null, outputTokens: null },
      durationMs: 1000,
      ok: true,
    },
    {
      role: 'implementer' as const,
      choice: { cli: 'claude' as const, model: 'modelo' },
      usage: { costUsd: 3.22, inputTokens: null, outputTokens: null },
      durationMs: 1000,
      ok: true,
    },
  ];

  it('muestra lo gastado solo con el formulario abierto y sin la última vez', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.calls = calls;
    render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.queryByText(/Llevas gastados/)).not.toBeInTheDocument();
    expect(screen.queryByText(/La última vez/)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const spending = screen.getByText(
      'Llevas gastados 6,42 USD en esta petición.',
    );
    expect(spending).toHaveClass('hint');
    expect(spending.tagName).toBe('P');
    expect(screen.queryByText(/La última vez/)).not.toBeInTheDocument();
  });

  it('no muestra ningún importe si ninguna llamada informa del coste', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.calls = calls.map((call) => ({
      ...call,
      usage: { ...call.usage, costUsd: null },
    }));
    render(ResultDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(screen.queryByText(/Llevas gastados/)).not.toBeInTheDocument();
    expect(screen.queryByText(/La última vez/)).not.toBeInTheDocument();
  });

  it('envuelve el párrafo para no desbordar en estrecho', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/ResultDecision.svelte'),
      'utf8',
    );
    expect(source).toContain('class="hint spending"');
    expect(source).toMatch(
      /\.spending\s*\{[^}]*overflow-wrap:\s*anywhere/,
    );
  });
});
