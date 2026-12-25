import { beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import SpecDecision from './SpecDecision.svelte';
import { getRunDraft, setRunDraft } from './drafts';
import { makeRun } from '../test/fixtures';
import type { ApprovalView, Change, RunAgent } from './api';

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

function makeView(
  id = 'r1',
  tree = 'arbol-1',
  questions: string[] = [],
): ApprovalView {
  const change: Change = {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: questions,
    tasks: [],
  };
  return {
    run: makeRun({
      id,
      phase: { name: 'awaitingSpec' },
      change,
    }),
    tree,
    documents: [],
    patch: null,
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe('SpecDecision', () => {
  it('muestra la barra y aprueba desactivando los botones mientras envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onApprove = vi.fn().mockReturnValue(pending.promise);
    render(SpecDecision, {
      view: makeView(),
      onApprove,
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByText('¿Seguimos con este plan?')).toBeInTheDocument();
    expect(screen.getByText('Nadie ha tocado tu código todavía.')).toBeInTheDocument();
    const approve = screen.getByRole('button', { name: 'Aprobar propuesta' });
    const request = screen.getByRole('button', { name: 'Pedir cambios' });
    expect(approve).toHaveClass('turn');

    await user.click(approve);
    expect(onApprove).toHaveBeenCalledTimes(1);
    expect(approve).toBeDisabled();
    expect(request).toBeDisabled();

    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(approve).not.toBeDisabled());
    expect(request).not.toBeDisabled();
  });

  it('abre el formulario enfocando el campo, conserva el borrador al cancelar y vuelve al botón', async () => {
    const user = userEvent.setup();
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await waitFor(() => expect(textarea).toHaveFocus());
    expect(
      screen.queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeInTheDocument();

    await user.type(textarea, '  Revisa el alcance  ');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('  Revisa el alcance  ');
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(
      screen.queryByLabelText('Comentario para pedir cambios'),
    ).not.toBeInTheDocument();
    const opener = screen.getByRole('button', {
      name: 'Seguir con tu comentario',
    });
    await waitFor(() => expect(opener).toHaveFocus());

    await user.click(opener);
    expect(screen.getByLabelText('Comentario para pedir cambios')).toHaveValue(
      '  Revisa el alcance  ',
    );
  });

  it('no envía comentarios en blanco y desactiva mientras envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRequestChanges = vi.fn().mockReturnValue(pending.promise);
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, '   ');
    const send = screen.getByRole('button', { name: 'Enviar' });
    expect(send).toBeDisabled();
    await user.click(send);
    expect(onRequestChanges).not.toHaveBeenCalled();

    await user.type(textarea, 'Cambia algo');
    await user.click(send);
    expect(onRequestChanges).toHaveBeenCalledWith('Cambia algo', false);
    expect(send).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled();
    pending.resolve(true);
    await flushMicrotasks();
  });

  it('conserva el borrador al fallar y lo borra solo con éxito', async () => {
    const user = userEvent.setup();
    const view = makeView();
    const failing = vi.fn().mockResolvedValue(false);
    const first = render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: failing,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, '  Revisa el alcance  ');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(failing).toHaveBeenCalledWith('Revisa el alcance', false),
    );
    expect(textarea).toHaveValue('  Revisa el alcance  ');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('  Revisa el alcance  ');
    expect(screen.getByRole('button', { name: 'Enviar' })).not.toBeDisabled();
    first.unmount();

    const succeeding = vi.fn().mockResolvedValue(true);
    const second = render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: succeeding,
    });
    await user.click(
      screen.getByRole('button', { name: 'Seguir con tu comentario' }),
    );
    const restored = screen.getByLabelText('Comentario para pedir cambios');
    expect(restored).toHaveValue('  Revisa el alcance  ');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() => expect(succeeding).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(getRunDraft('r1', 'comment:requestChanges')).toBe(''));
    second.unmount();

    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(screen.getByRole('button', { name: 'Pedir cambios' })).toBeInTheDocument();
  });

  it('al tener éxito borra el borrador de la ejecución enviada aunque cambie la vista', async () => {
    const user = userEvent.setup();
    const viewA = makeView('r1', 'a');
    const viewB = makeView('r2', 'b');
    const pending = deferred<boolean>();
    const onRequestChanges = vi.fn().mockReturnValue(pending.promise);
    const rendered = render(SpecDecision, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Comentario de A',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith('Comentario de A', false);
    setRunDraft('r2', 'comment:requestChanges', 'Borrador de B');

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
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('');
    expect(getRunDraft('r2', 'comment:requestChanges')).toBe('Borrador de B');
  });

  it('envía con Cmd+Intro', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const textarea = screen.getByLabelText('Comentario para pedir cambios');
    await user.type(textarea, 'Comentario rápido');
    await fireEvent.keyDown(textarea, { key: 'Enter', metaKey: true });
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith('Comentario rápido', false),
    );
  });
});

describe('SpecDecision: hallazgos marcados', () => {
  function viewWithFindings(round = 1): ApprovalView {
    const view = makeView();
    view.run.specReviews = [
      {
        kind: 'design',
        round,
        summary: 'Resumen',
        findings: [
          { blocking: false, quote: 'cita A', problem: 'problema A', suggestion: 'haz A' },
          { blocking: true, quote: 'cita B', problem: 'problema B', suggestion: '' },
        ],
      },
    ];
    return view;
  }

  async function open(user: ReturnType<typeof userEvent.setup>) {
    await user.click(screen.getByRole('button', { name: /Pedir cambios|Seguir con/ }));
  }

  it('sin comentario envía los marcados', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(SpecDecision, {
      view: viewWithFindings(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    expect(
      screen.getByRole('group', { name: 'Hallazgos que quieres corregir' }),
    ).toBeInTheDocument();
    for (const box of screen.getAllByRole('checkbox')) {
      expect(box).not.toBeChecked();
    }
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeDisabled();
    await user.click(screen.getByRole('checkbox', { name: 'problema A' }));
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith(
      'Corrige también estos hallazgos de la revisión:\n- Cita: «cita A». Problema: problema A Sugerencia: haz A',
      false,
    );
  });

  it('con comentario los añade detrás y conserva lo marcado solo en la misma ronda', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const first = render(SpecDecision, {
      view: viewWithFindings(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    await user.click(screen.getByRole('checkbox', { name: /problema B/ }));
    first.unmount();

    const other = render(SpecDecision, {
      view: viewWithFindings(2),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    expect(screen.getByRole('checkbox', { name: /problema B/ })).not.toBeChecked();
    other.unmount();

    render(SpecDecision, {
      view: viewWithFindings(),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    expect(screen.getByRole('checkbox', { name: /Bloqueante problema B/ })).toBeChecked();
    await user.type(screen.getByLabelText('Comentario para pedir cambios'), 'Cambia esto');
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith(
      'Cambia esto\n\nCorrige también estos hallazgos de la revisión:\n- Cita: «cita B». Problema: problema B',
      false,
    );
  });

  it('indica desde qué ronda está pendiente un hallazgo y conserva lo marcado aunque cambie since', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const makePendingView = (since: number): ApprovalView => {
      const view = makeView();
      view.run.specReviews = [
        {
          kind: 'design',
          round: 3,
          summary: 'Resumen',
          findings: [
            {
              blocking: false,
              quote: 'cita A',
              problem: 'problema A',
              suggestion: 'haz A',
              since,
            },
            {
              blocking: true,
              quote: 'cita B',
              problem: 'problema B',
              suggestion: '',
            },
          ],
        },
      ];
      return view;
    };

    const first = render(SpecDecision, {
      view: makePendingView(1),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    expect(screen.getByText('Pendiente desde la ronda 1')).toBeInTheDocument();
    expect(screen.getAllByText(/Pendiente desde la ronda/)).toHaveLength(1);
    await user.click(screen.getByRole('checkbox', { name: /problema A/ }));
    first.unmount();

    render(SpecDecision, {
      view: makePendingView(2),
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await open(user);
    expect(screen.getByText('Pendiente desde la ronda 2')).toBeInTheDocument();
    expect(screen.getByRole('checkbox', { name: /problema A/ })).toBeChecked();
  });

  it('en un grupo pendiente indica el since más bajo', async () => {
    const user = userEvent.setup();
    const view = makeView();
    const runAgent = (id: string, name: string): RunAgent => ({
      id,
      name,
      kind: 'reviewer',
      paths: [],
      stages: ['spec'],
      choice: null,
      skills: [],
      hash: `h-${id}`,
    });
    view.run.agents = [runAgent('g1', 'Seguridad'), runAgent('g2', 'Rendimiento')];
    const quote = 'El envío es gratis a partir de 50 €';
    const problem = 'problema compartido entre revisores';
    view.run.specReviews = [
      {
        kind: 'custom',
        agent: 'g1',
        round: 3,
        summary: 'Seguridad',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: '',
            since: 2,
          },
        ],
      },
      {
        kind: 'custom',
        agent: 'g2',
        round: 3,
        summary: 'Rendimiento',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: '',
            since: 1,
          },
        ],
      },
    ];

    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await open(user);
    expect(
      screen.getAllByRole('checkbox', { name: /problema compartido entre revisores/ }),
    ).toHaveLength(1);
    expect(screen.getByText('Pendiente desde la ronda 1')).toBeInTheDocument();
  });

  it('sin hallazgos solo ofrece el comentario y la casilla de no revisar', async () => {
    const user = userEvent.setup();
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await open(user);
    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    expect(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    ).toBeInTheDocument();
  });
});

describe('SpecDecision: hallazgos descartados', () => {
  function viewWithDismissed(dismissed: { a?: boolean; b?: boolean } = {}) {
    const view = makeView();
    view.run.specReviews = [
      {
        kind: 'design',
        round: 1,
        summary: 'Resumen',
        findings: [
          {
            blocking: false,
            quote: 'cita A',
            problem: 'problema A',
            suggestion: 'haz A',
            ...(dismissed.a ? { dismissed: true } : {}),
          },
          {
            blocking: true,
            quote: 'cita B',
            problem: 'problema B',
            suggestion: '',
            ...(dismissed.b ? { dismissed: true } : {}),
          },
        ],
      },
    ];
    return view;
  }

  it('descarta desde Pedir cambios sin marcar la casilla y conserva comentario y demás casillas', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    const view = viewWithDismissed();
    const rendered = render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges,
      onDismiss,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia esto',
    );
    await user.click(screen.getByRole('checkbox', { name: /problema B/ }));
    const buttonA = screen.getByRole('button', {
      name: 'No es un problema: problema A',
    });
    await user.click(buttonA);

    expect(onDismiss).toHaveBeenCalledWith(
      [{ quote: 'cita A', problem: 'problema A' }],
      true,
    );
    expect(screen.getByRole('checkbox', { name: 'problema A' })).not.toBeChecked();

    const props = {
      onApprove: vi.fn(),
      onRequestChanges,
      onDismiss,
    };
    await rendered.rerender({
      view: viewWithDismissed({ a: true }),
      ...props,
    });
    expect(
      screen.getByLabelText('Comentario para pedir cambios'),
    ).toHaveValue('Cambia esto');
    expect(screen.queryByRole('checkbox', { name: 'problema A' })).toBeNull();
    expect(
      screen.getByRole('checkbox', { name: /Bloqueante problema B/ }),
    ).toBeChecked();

    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith(
      'Cambia esto\n\nCorrige también estos hallazgos de la revisión:\n- Cita: «cita B». Problema: problema B',
      false,
    );
  });

  it('un hallazgo marcado que se descarta no se envía y al recuperarlo no vuelve marcado', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    const view = viewWithDismissed();
    const props = {
      onApprove: vi.fn(),
      onRequestChanges,
      onDismiss,
    };
    const rendered = render(SpecDecision, { view, ...props });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia esto',
    );
    await user.click(screen.getByRole('checkbox', { name: 'problema A' }));
    await user.click(
      screen.getByRole('button', { name: 'No es un problema: problema A' }),
    );
    await rendered.rerender({
      view: viewWithDismissed({ a: true }),
      ...props,
    });
    expect(screen.queryByRole('checkbox', { name: 'problema A' })).toBeNull();
    expect(
      screen.getByLabelText('Comentario para pedir cambios'),
    ).toHaveValue('Cambia esto');

    await rendered.rerender({ view: viewWithDismissed(), ...props });
    expect(screen.getByRole('checkbox', { name: 'problema A' })).not.toBeChecked();
    expect(
      screen.getByLabelText('Comentario para pedir cambios'),
    ).toHaveValue('Cambia esto');

    await user.click(screen.getByRole('checkbox', { name: 'problema A' }));
    await user.click(
      screen.getByRole('button', { name: 'No es un problema: problema A' }),
    );
    await rendered.rerender({
      view: viewWithDismissed({ a: true }),
      ...props,
    });
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRequestChanges).toHaveBeenCalledWith('Cambia esto', false);
  });
});

describe('SpecDecision: respuestas a las dudas', () => {
  it('con una respuesta sustituye Aprobar propuesta por Enviar respuestas y al borrarla vuelve', async () => {
    const questions = ['¿Desde qué importe?', '¿Qué países?'];
    const view = makeView('r1', 'arbol-1', questions);
    const props = {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    };
    const rendered = render(SpecDecision, { ...props, answers: ['', ''] });
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Enviar respuestas' }),
    ).not.toBeInTheDocument();

    await rendered.rerender({ ...props, answers: ['50 €', ''] });
    expect(
      screen.queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    ).toHaveClass('turn');
    expect(
      screen.getByRole('button', { name: 'Pedir cambios' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Has respondido a una duda')).toBeInTheDocument();
    expect(
      screen.getByText(
        'La propuesta se rehace con tus respuestas. Para aprobarla tal cual, bórralas.',
      ),
    ).toBeInTheDocument();

    await rendered.rerender({ ...props, answers: ['50 €', 'UE'] });
    expect(screen.getByText('Has respondido a 2 dudas')).toBeInTheDocument();

    await rendered.rerender({
      ...props,
      answers: ['50 €', 'UE'],
      busy: true,
    });
    expect(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    ).toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Pedir cambios' }),
    ).toBeDisabled();

    await rendered.rerender({ ...props, answers: ['   ', ''] });
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Enviar respuestas' }),
    ).not.toBeInTheDocument();
    expect(screen.getByText('¿Seguimos con este plan?')).toBeInTheDocument();
  });

  it('envía solo las respuestas no vacías con el texto exacto', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const view = makeView('r1', 'arbol-1', [
      '¿Desde qué importe?',
      '¿Qué países?',
    ]);
    render(SpecDecision, {
      view,
      answers: ['50 €', '   '],
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    expect(onRequestChanges).toHaveBeenCalledWith(
      'Respuestas a tus dudas:\n- Duda: ¿Desde qué importe?\n  Respuesta: 50 €',
      false,
    );
  });

  it('con comentario y hallazgos marcados envía respuestas, comentario y hallazgos', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const view = makeView('r1', 'arbol-1', ['¿Qué países?']);
    view.run.specReviews = [
      {
        kind: 'design',
        round: 1,
        summary: 'Resumen',
        findings: [
          {
            blocking: false,
            quote: 'cita A',
            problem: 'problema A',
            suggestion: 'haz A',
          },
        ],
      },
    ];
    render(SpecDecision, {
      view,
      answers: ['España'],
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia el enfoque',
    );
    await user.click(screen.getByRole('checkbox', { name: 'problema A' }));
    await user.click(screen.getByRole('button', { name: 'Enviar' }));

    expect(onRequestChanges).toHaveBeenCalledWith(
      [
        'Cambia el enfoque',
        '',
        'Respuestas a tus dudas:',
        '- Duda: ¿Qué países?',
        '  Respuesta: España',
        '',
        'Corrige también estos hallazgos de la revisión:',
        '- Cita: «cita A». Problema: problema A Sugerencia: haz A',
      ].join('\n'),
      false,
    );
  });

  it('conserva respuestas y comentario al fallar, y los borra con éxito', async () => {
    const user = userEvent.setup();
    const view = makeView('r1', 'arbol-1', ['¿Qué países?']);
    setRunDraft('r1', 'answers:spec', JSON.stringify({ '¿Qué países?': 'UE' }));
    setRunDraft('r1', 'comment:requestChanges', 'Un comentario');
    const failing = vi.fn().mockResolvedValue(false);
    const onAnswersCleared = vi.fn();
    const first = render(SpecDecision, {
      view,
      answers: ['UE'],
      onApprove: vi.fn(),
      onRequestChanges: failing,
      onAnswersCleared,
    });

    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    await waitFor(() => expect(failing).toHaveBeenCalledTimes(1));
    expect(getRunDraft('r1', 'answers:spec')).toContain('UE');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('Un comentario');
    expect(onAnswersCleared).not.toHaveBeenCalled();
    first.unmount();

    const succeeding = vi.fn().mockResolvedValue(true);
    const second = render(SpecDecision, {
      view,
      answers: ['UE'],
      onApprove: vi.fn(),
      onRequestChanges: succeeding,
      onAnswersCleared,
    });
    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    await waitFor(() => expect(succeeding).toHaveBeenCalledTimes(1));
    expect(getRunDraft('r1', 'answers:spec')).toBe('');
    expect(getRunDraft('r1', 'comment:requestChanges')).toBe('');
    expect(onAnswersCleared).toHaveBeenCalledWith('r1');
    second.unmount();
  });
});

describe('SpecDecision: hallazgos agrupados y agentes', () => {
  function runAgent(id: string, name: string): RunAgent {
    return {
      id,
      name,
      kind: 'reviewer',
      paths: [],
      stages: ['spec'],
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
    view.run.specReviews = [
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

    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges,
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));

    expect(
      screen.getAllByRole('checkbox', { name: /problema compartido/ }),
    ).toHaveLength(1);
    expect(screen.getByText('(Seguridad y Rendimiento)')).toBeInTheDocument();
    await user.click(
      screen.getByRole('checkbox', { name: /problema compartido/ }),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));

    expect(onRequestChanges).toHaveBeenCalledTimes(1);
    const message = onRequestChanges.mock.calls[0][0] as string;
    expect(message.match(/- Cita:/g)).toHaveLength(1);
    expect(message).toContain(
      `- Cita: «${quote}». Problema: ${problem} Sugerencia: Revisa el límite`,
    );
  });

  it('un agente propio retirado no deja hallazgos viejos', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.agents = [];
    view.run.specReviews = [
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
        kind: 'design',
        round: 2,
        summary: 'Revisión actual',
        findings: [],
      },
    ];

    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));

    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    expect(
      screen.queryByText(/problema viejo del agente retirado/),
    ).not.toBeInTheDocument();
  });
});

describe('SpecDecision: no volver a revisar', () => {
  it('la casilla lleva etiqueta y explicación asociada y se desmarca al cancelar y al reabrir', async () => {
    const user = userEvent.setup();
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const box = screen.getByRole('checkbox', {
      name: 'No volver a revisarla',
    });
    expect(box).not.toBeChecked();
    const hint = screen.getByText(
      'Para retoques: es más rápido y gasta menos, pero nadie comprobará la propuesta nueva.',
    );
    expect(box).toHaveAttribute('aria-describedby', hint.id);

    await user.click(box);
    expect(box).toBeChecked();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    await user.click(
      screen.getByRole('button', { name: /Pedir cambios|Seguir con/ }),
    );
    expect(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    ).not.toBeChecked();
  });

  it('no guarda la casilla en borradores ni la arrastra al cambiar de ejecución', async () => {
    const user = userEvent.setup();
    const viewA = makeView('r1', 'a');
    const viewB = makeView('r2', 'b');
    const rendered = render(SpecDecision, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.click(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    );
    await rendered.rerender({
      view: viewB,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    ).not.toBeChecked();
  });

  it('envía skipReview true solo si está marcada y la desmarca tras enviar', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.type(
      screen.getByLabelText('Comentario para pedir cambios'),
      'Cambia el texto',
    );
    await user.click(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith(
        'Cambia el texto',
        true,
      ),
    );

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    ).not.toBeChecked();
  });

  it('Enviar respuestas sin abrir el formulario manda skipReview false', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const view = makeView('r1', 'arbol', ['¿Qué países?']);
    view.run.specUnreviewed = true;
    render(SpecDecision, {
      view,
      answers: ['España'],
      onApprove: vi.fn(),
      onRequestChanges,
      onReview: vi.fn(),
    });

    expect(
      screen.queryByRole('button', { name: 'Revisarla ahora' }),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    );
    expect(onRequestChanges).toHaveBeenCalledWith(
      'Respuestas a tus dudas:\n- Duda: ¿Qué países?\n  Respuesta: España',
      false,
    );
  });

  it('con el formulario abierto y respuestas incluidas respeta la casilla', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    const view = makeView('r1', 'arbol', ['¿Qué países?']);
    view.run.specUnreviewed = true;
    render(SpecDecision, {
      view,
      answers: ['España'],
      onApprove: vi.fn(),
      onRequestChanges,
      onReview: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    await user.click(
      screen.getByRole('checkbox', { name: 'No volver a revisarla' }),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith(
        'Respuestas a tus dudas:\n- Duda: ¿Qué países?\n  Respuesta: España',
        true,
      ),
    );
  });
});

describe('SpecDecision: revisarla ahora', () => {
  it('solo aparece con specUnreviewed, sin formulario abierto y sin respuestas pendientes', async () => {
    const user = userEvent.setup();
    const view = makeView('r1', 'arbol', ['¿Qué países?']);
    view.run.specUnreviewed = true;
    const props = {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
      onReview: vi.fn().mockResolvedValue(true),
    };
    const rendered = render(SpecDecision, props);

    const review = screen.getByRole('button', { name: 'Revisarla ahora' });
    expect(review).not.toHaveClass('turn');
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toHaveClass('turn');

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    expect(
      screen.queryByRole('button', { name: 'Revisarla ahora' }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(
      screen.getByRole('button', { name: 'Revisarla ahora' }),
    ).toBeInTheDocument();

    await rendered.rerender({ ...props, answers: ['España'] });
    expect(
      screen.queryByRole('button', { name: 'Revisarla ahora' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Enviar respuestas' }),
    ).toBeInTheDocument();
  });

  it('no aparece cuando specUnreviewed falta', async () => {
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
      onReview: vi.fn(),
    });
    expect(
      screen.queryByRole('button', { name: 'Revisarla ahora' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
  });

  it('pide revisar, desactiva mientras envía y tolera errores', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onReview = vi.fn().mockReturnValue(pending.promise);
    const view = makeView();
    view.run.specUnreviewed = true;
    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
      onReview,
    });

    const review = screen.getByRole('button', { name: 'Revisarla ahora' });
    await user.click(review);
    expect(onReview).toHaveBeenCalledTimes(1);
    expect(review).toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeDisabled();

    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(review).not.toBeDisabled());
  });
});

describe('SpecDecision: gasto al pedir cambios', () => {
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

  it('muestra el gasto y la última ronda solo con el formulario abierto', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.calls = calls;
    render(SpecDecision, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.queryByText(/Llevas gastados/)).not.toBeInTheDocument();
    expect(screen.queryByText(/La última vez/)).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Pedir cambios' }));
    const spending = screen.getByText(
      'Llevas gastados 6,42 USD en esta petición. La última vez, redactarla costó 1,03 USD y revisarla 2,17 USD.',
    );
    expect(spending).toHaveClass('hint');
    expect(spending.tagName).toBe('P');
  });

  it('no muestra ningún importe si ninguna llamada informa del coste', async () => {
    const user = userEvent.setup();
    const view = makeView();
    view.run.calls = calls.map((call) => ({
      ...call,
      usage: { ...call.usage, costUsd: null },
    }));
    render(SpecDecision, {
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
      resolve(process.cwd(), 'src/lib/SpecDecision.svelte'),
      'utf8',
    );
    expect(source).toContain('class="hint spending"');
    expect(source).toMatch(
      /\.spending\s*\{[^}]*overflow-wrap:\s*anywhere/,
    );
  });
});
