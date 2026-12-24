import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import SpecDecision from './SpecDecision.svelte';
import { getRunDraft, setRunDraft } from './drafts';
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

function makeView(id = 'r1', tree = 'arbol-1'): ApprovalView {
  const change: Change = {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: [],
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
    expect(onRequestChanges).toHaveBeenCalledWith('Cambia algo');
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
    await waitFor(() => expect(failing).toHaveBeenCalledWith('Revisa el alcance'));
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
    expect(onRequestChanges).toHaveBeenCalledWith('Comentario de A');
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
      expect(onRequestChanges).toHaveBeenCalledWith('Comentario rápido'),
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
    );
  });

  it('sin hallazgos solo ofrece el comentario', async () => {
    const user = userEvent.setup();
    render(SpecDecision, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    await open(user);
    expect(screen.queryByRole('checkbox')).toBeNull();
  });
});
