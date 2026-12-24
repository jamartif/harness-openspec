import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import SpecApproval from './SpecApproval.svelte';
import { makeRun } from '../test/fixtures';
import type { ApprovalView, Change } from './api';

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

function makeChange(overrides: Partial<Change> = {}): Change {
  return {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: ['¿A partir de qué importe?', '¿Todos los países?'],
    tasks: [
      {
        title: 'Calcular el envío',
        instructions: 'Primera instrucción.\nSegunda instrucción.',
        files: ['src/envio.ts'],
        commit: null,
        lastFailure: null,
      },
    ],
    ...overrides,
  };
}

function makeView(options: {
  id?: string;
  change?: Change | null;
  specReviews?: ApprovalView['run']['specReviews'];
  documents?: ApprovalView['documents'];
  tree?: string;
  baseline?: ApprovalView['run']['baseline'];
} = {}): ApprovalView {
  const id = options.id ?? 'r1';
  const run = makeRun({
    id,
    phase: { name: 'awaitingSpec' },
    change: options.change === undefined ? makeChange() : options.change,
    specReviews: options.specReviews ?? [],
    baseline: options.baseline ?? [],
  });
  return {
    run,
    tree: options.tree ?? 'arbol-1',
    documents: options.documents ?? [
      { path: 'proposal.md', content: '# Propuesta\nContenido completo.' },
      { path: 'tasks.md', content: '- [ ] Tarea' },
    ],
    patch: null,
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe('SpecApproval', () => {
  it('muestra título, dudas destacadas, tareas con instrucciones y documentos completos en pre', () => {
    const { container } = render(SpecApproval, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByText('Añadir envío gratis')).toBeInTheDocument();
    expect(screen.getByText('¿A partir de qué importe?')).toBeInTheDocument();
    expect(screen.getByText('¿Todos los países?')).toBeInTheDocument();
    const questions = screen.getByText('¿A partir de qué importe?').closest('section');
    expect(questions).toHaveClass('open-questions');

    expect(screen.getByText('Calcular el envío')).toBeInTheDocument();
    const instructions = screen.getByText(/Primera instrucción/);
    expect(instructions.textContent).toContain('Segunda instrucción.');
    expect(instructions).toHaveClass('pre-wrap');

    const documents = container.querySelectorAll('pre.document-content');
    expect(documents).toHaveLength(2);
    expect(documents[0].textContent).toBe('# Propuesta\nContenido completo.');
    expect(screen.getByText('proposal.md')).toBeInTheDocument();
    expect(screen.getByText('tasks.md')).toBeInTheDocument();
  });

  it('muestra la última ronda de cada tipo, bloqueantes primero y avisa junto a los botones', () => {
    const view = makeView({
      specReviews: [
        {
          kind: 'comprehension',
          round: 1,
          summary: 'Resumen viejo',
          findings: [
            {
              blocking: false,
              quote: 'cita vieja',
              problem: 'problema viejo',
              suggestion: 'sugerencia vieja',
            },
          ],
        },
        {
          kind: 'comprehension',
          round: 2,
          summary: 'Resumen actual',
          findings: [
            {
              blocking: false,
              quote: 'cita menor',
              problem: 'problema menor',
              suggestion: 'sugerencia menor',
            },
            {
              blocking: true,
              quote: 'cita grave',
              problem: 'problema grave',
              suggestion: 'sugerencia grave',
            },
          ],
        },
        {
          kind: 'design',
          round: 1,
          summary: 'Diseño actual',
          findings: [],
        },
      ],
    });
    render(SpecApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByText('Resumen actual')).toBeInTheDocument();
    expect(screen.getByText('Diseño actual')).toBeInTheDocument();
    expect(screen.queryByText('Resumen viejo')).not.toBeInTheDocument();
    expect(screen.queryByText('cita vieja')).not.toBeInTheDocument();

    const findingItems = document.querySelectorAll('.finding');
    expect(
      [...findingItems].map(
        (item) => item.querySelectorAll('p')[2].textContent,
      ),
    ).toEqual([
      'Problema: problema grave',
      'Problema: problema menor',
    ]);

    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(within(actions).getByText(/bloqueante sin resolver/)).toBeInTheDocument();
    expect(within(actions).getByText('problema grave')).toBeInTheDocument();
    expect(within(actions).getByRole('button', { name: 'Aprobar' })).toBeInTheDocument();
  });

  it('aprueba con su árbol y desactiva los botones mientras se envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onApprove = vi.fn().mockReturnValue(pending.promise);
    render(SpecApproval, {
      view: makeView({ tree: 'arbol-x' }),
      onApprove,
      onRequestChanges: vi.fn(),
    });

    const approve = screen.getByRole('button', { name: 'Aprobar' });
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, 'Cambia algo');
    const request = screen.getByRole('button', { name: 'Pedir cambios' });

    await user.click(approve);
    expect(onApprove).toHaveBeenCalledTimes(1);
    expect(approve).toBeDisabled();
    expect(request).toBeDisabled();

    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(approve).not.toBeDisabled());
    expect(request).not.toBeDisabled();
  });

  it('no envía comentarios en blanco', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(SpecApproval, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });

    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, '   ');
    const button = screen.getByRole('button', { name: 'Pedir cambios' });
    expect(button).toBeDisabled();
    await user.click(button);
    expect(onRequestChanges).not.toHaveBeenCalled();
  });

  it('conserva el borrador al fallar y lo borra solo con éxito', async () => {
    const user = userEvent.setup();
    const view = makeView();
    const failing = vi.fn().mockResolvedValue(false);
    const first = render(SpecApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: failing,
    });

    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, '  Revisa el alcance  ');
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await waitFor(() =>
      expect(failing).toHaveBeenCalledWith('Revisa el alcance'),
    );
    expect(textarea).toHaveValue('  Revisa el alcance  ');

    first.unmount();
    const succeeding = vi.fn().mockResolvedValue(true);
    const second = render(SpecApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: succeeding,
    });
    const restored = screen.getByLabelText('Comentario para pedir cambios');
    expect(restored).toHaveValue('  Revisa el alcance  ');
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await waitFor(() => expect(succeeding).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(restored).toHaveValue(''));

    second.unmount();
    render(SpecApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(screen.getByLabelText('Comentario para pedir cambios')).toHaveValue(
      '',
    );
  });

  it('al tener éxito borra el borrador de la ejecución enviada aunque cambie la vista', async () => {
    const user = userEvent.setup();
    const viewA = makeView({ id: 'r1', tree: 'a' });
    const viewB = makeView({ id: 'r2', tree: 'b' });
    const pending = deferred<boolean>();
    const onRequestChanges = vi.fn().mockReturnValue(pending.promise);
    const rendered = render(SpecApproval, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Comentario de A',
    );
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(onRequestChanges).toHaveBeenCalledWith('Comentario de A');

    await rendered.rerender({
      view: viewB,
      onApprove: vi.fn(),
      onRequestChanges,
    });
    const textareaB = screen.getByLabelText('Comentario para pedir cambios');
    expect(textareaB).toHaveValue('');

    pending.resolve(true);
    await flushMicrotasks();
    expect(textareaB).toHaveValue('');

    rendered.unmount();
    render(SpecApproval, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(screen.getByLabelText('Comentario para pedir cambios')).toHaveValue(
      '',
    );
  });

  it('muestra el diagnóstico antes que las dudas', () => {
    render(SpecApproval, {
      view: makeView({
        change: makeChange({
          diagnosis: {
            expected: 'El envío cuesta 5 €',
            observed: 'El envío sale gratis',
            cause: 'La condición de envío gratis está invertida en src/envio.ts.',
          },
          openQuestions: ['¿Afecta a todos los países?'],
        }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByRole('heading', { name: 'Diagnóstico' })).toBeInTheDocument();
    expect(screen.getByText('Se espera')).toBeInTheDocument();
    expect(screen.getByText('El envío cuesta 5 €')).toBeInTheDocument();
    expect(screen.getByText('Ocurre')).toBeInTheDocument();
    expect(screen.getByText('El envío sale gratis')).toBeInTheDocument();
    expect(screen.getByText('Causa')).toBeInTheDocument();
    expect(
      screen.getByText(
        'La condición de envío gratis está invertida en src/envio.ts.',
      ),
    ).toBeInTheDocument();

    const diagnosis = screen.getByRole('heading', { name: 'Diagnóstico' }).closest('section')!;
    const questions = screen.getByText('Dudas abiertas').closest('section')!;
    expect(
      diagnosis.compareDocumentPosition(questions) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it('avisa junto al botón cuando no hay reproducción, con su motivo', () => {
    render(SpecApproval, {
      view: makeView({
        change: makeChange({
          noReproductionReason: 'Es un defecto visual sin comprobación automática.',
        }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(
      within(actions).getByText(
        'No hay un test que demuestre el arreglo: Es un defecto visual sin comprobación automática.',
      ),
    ).toBeInTheDocument();
  });

  it('avisa de las comprobaciones que ya fallaban con su salida y abre la configuración', async () => {
    const user = userEvent.setup();
    const onOpenProjectSettings = vi.fn();
    render(SpecApproval, {
      view: makeView({
        baseline: [
          {
            name: 'tests',
            passed: true,
            failedBefore: false,
            outputTail: 'todo bien',
            durationMs: 10,
          },
          {
            name: 'lint',
            passed: false,
            failedBefore: false,
            outputTail: 'sh: lint: command not found',
            durationMs: 5,
          },
        ],
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
      onOpenProjectSettings,
    });

    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(
      within(actions).getByText(
        /Estas comprobaciones ya fallaban antes de empezar, así que no detectarán errores nuevos/,
      ),
    ).toBeInTheDocument();
    expect(
      within(actions).getByText(
        /Si el comando está mal, corrígelo en la configuración, descarta esta ejecución y pídelo de nuevo\./,
      ),
    ).toBeInTheDocument();
    expect(within(actions).getByText('lint')).toBeInTheDocument();
    expect(within(actions).queryByText('tests')).not.toBeInTheDocument();
    const output = within(actions).getByText('sh: lint: command not found');
    expect(output.tagName).toBe('PRE');
    expect(output.closest('details')).not.toBeNull();

    await user.click(
      within(actions).getByRole('button', {
        name: 'Abrir configuración del proyecto',
      }),
    );
    expect(onOpenProjectSettings).toHaveBeenCalledTimes(1);
  });

  it('pinta como texto el HTML del diagnóstico, del motivo y de las salidas que ya fallaban', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(SpecApproval, {
      view: makeView({
        change: makeChange({
          diagnosis: {
            expected: `Esperado ${payload}`,
            observed: `Observado ${payload}`,
            cause: `Causa ${payload}`,
          },
          noReproductionReason: `Motivo ${payload}`,
        }),
        baseline: [
          {
            name: `check ${payload}`,
            passed: false,
            failedBefore: false,
            outputTail: `salida ${payload}`,
            durationMs: 1,
          },
        ],
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    const text = document.body.textContent ?? '';
    expect(text).toContain(`Esperado ${payload}`);
    expect(text).toContain(`Observado ${payload}`);
    expect(text).toContain(`Causa ${payload}`);
    expect(text).toContain(`Motivo ${payload}`);
    expect(text).toContain(`check ${payload}`);
    expect(text).toContain(`salida ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });

  it('tolera una propuesta antigua sin diagnóstico ni motivo de no reproducción', () => {
    render(SpecApproval, {
      view: makeView({ change: makeChange() }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(
      screen.queryByRole('heading', { name: 'Diagnóstico' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/No hay un test que demuestre el arreglo/),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/Estas comprobaciones ya fallaban/),
    ).not.toBeInTheDocument();
  });

  it('pinta como texto el HTML de título, dudas, documentos y hallazgos', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const view = makeView({
      change: makeChange({
        title: `Título ${payload}`,
        openQuestions: [`Duda ${payload}`],
        tasks: [
          {
            title: `Tarea ${payload}`,
            instructions: `Instrucciones ${payload}`,
            files: [],
            commit: null,
            lastFailure: null,
          },
        ],
      }),
      documents: [{ path: 'proposal.md', content: `Documento ${payload}` }],
      specReviews: [
        {
          kind: 'comprehension',
          round: 1,
          summary: `Resumen ${payload}`,
          findings: [
            {
              blocking: true,
              quote: `Cita ${payload}`,
              problem: `Problema ${payload}`,
              suggestion: `Sugerencia ${payload}`,
            },
          ],
        },
      ],
    });
    render(SpecApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    const text = document.body.textContent ?? '';
    expect(text).toContain(`Título ${payload}`);
    expect(text).toContain(`Duda ${payload}`);
    expect(text).toContain(`Instrucciones ${payload}`);
    expect(text).toContain(`Documento ${payload}`);
    expect(text).toContain(`Problema ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });
});
