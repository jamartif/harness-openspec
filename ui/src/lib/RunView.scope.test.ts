import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { makeRun, makeRunDetails } from '../test/fixtures';
import type { Run, Scoping } from './api';

const { getRunMock, runEventsMock, decideScopeMock, approvalViewMock } =
  vi.hoisted(() => ({
    getRunMock: vi.fn(),
    runEventsMock: vi.fn(),
    decideScopeMock: vi.fn(),
    approvalViewMock: vi.fn(),
  }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    getRun: getRunMock,
    runEvents: runEventsMock,
    decideScope: decideScopeMock,
    approvalView: approvalViewMock,
  };
});

import RunView from './RunView.svelte';

function makeScoping(overrides: Partial<Scoping> = {}): Scoping {
  return {
    revision: 1,
    proposal: {
      goal: 'Vender más <img src=x onerror=alert(1)>',
      included: ['Envío gratis'],
      excluded: ['Cupones'],
      alternatives: [
        { name: 'Por importe', description: 'Un umbral', tradeoffs: 'Simple' },
        { name: 'Por cliente', description: 'Un nivel', tradeoffs: 'Flexible' },
      ],
      recommended: 1,
      questions: [
        { question: '¿Desde qué importe?', assumption: '50 euros' },
        { question: '¿Qué países?', assumption: 'solo España' },
      ],
    },
    decision: null,
    feedback: null,
    amendments: [],
    ...overrides,
  };
}

function waiting(scoping = makeScoping()): Run {
  return makeRun({
    id: 'r1',
    depth: 'full',
    phase: { name: 'awaitingScope' },
    scoping,
  });
}

function show(run: Run) {
  getRunMock.mockResolvedValue(makeRunDetails({ run }));
  return render(RunView, { runId: 'r1' });
}

const approveButton = () =>
  screen.findByRole('button', { name: 'Aprobar alcance' });

beforeEach(() => {
  localStorage.clear();
  getRunMock.mockReset();
  runEventsMock.mockReset();
  decideScopeMock.mockReset();
  approvalViewMock.mockReset();
  runEventsMock.mockResolvedValue({ events: [], total: 0 });
  decideScopeMock.mockResolvedValue(undefined);
});

describe('RunView: decidir el alcance', () => {
  it('muestra el alcance como texto y aprueba la recomendada con respuestas vacías', async () => {
    const user = userEvent.setup();
    show(waiting());
    await approveButton();

    for (const name of [
      'Para qué',
      'Qué incluye',
      'Qué deja fuera',
      'Lo que necesito saber',
    ]) {
      expect(screen.getByRole('heading', { name })).toBeInTheDocument();
    }
    expect(screen.getByRole('group', { name: 'Cómo hacerlo' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Por cliente/ })).toBeChecked();
    expect(screen.getByText('Recomendada')).toBeInTheDocument();
    expect(screen.getByText('Si no respondes: 50 euros')).toBeInTheDocument();
    expect(screen.getByText('¿Es esto lo que quieres?')).toBeInTheDocument();
    expect(screen.getByText('Todavía no se ha redactado nada.')).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
    expect(screen.queryByRole('tab', { name: 'Documentos' })).toBeNull();
    expect(approvalViewMock).not.toHaveBeenCalled();

    await user.click(await approveButton());
    expect(decideScopeMock).toHaveBeenCalledWith('r1', {
      kind: 'approve',
      revision: 1,
      alternative: 1,
      answers: ['', ''],
      comment: '',
    });
  });

  it('pedir otro alcance añade la alternativa preferida y las respuestas', async () => {
    const user = userEvent.setup();
    show(waiting());
    await approveButton();

    await user.click(screen.getByRole('radio', { name: /Por importe/ }));
    await user.type(screen.getByLabelText('¿Qué países?'), 'UE');
    await user.click(screen.getByRole('button', { name: 'Pedir otro alcance' }));
    expect(screen.getByRole('button', { name: 'Enviar' })).toBeDisabled();
    await user.type(
      screen.getByLabelText('Comentario para pedir otro alcance'),
      'Más pequeño',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));

    expect(decideScopeMock).toHaveBeenCalledWith('r1', {
      kind: 'requestChanges',
      revision: 1,
      comment:
        'Más pequeño\n\nAlternativa preferida: Por importe\nRespuestas:\n- ¿Qué países?: UE',
    });
    await waitFor(() =>
      expect(localStorage.getItem('harness-openspec:drafts')).not.toContain('scope:1'),
    );
  });

  it('guarda el borrador por revisión', async () => {
    const user = userEvent.setup();
    const first = show(waiting());
    await approveButton();
    await user.click(screen.getByRole('radio', { name: /Por importe/ }));
    await user.type(screen.getByLabelText('¿Desde qué importe?'), '30');
    first.unmount();

    const same = show(waiting());
    await approveButton();
    expect(screen.getByRole('radio', { name: /Por importe/ })).toBeChecked();
    expect(screen.getByLabelText('¿Desde qué importe?')).toHaveValue('30');
    same.unmount();

    show(waiting(makeScoping({ revision: 2 })));
    await approveButton();
    expect(screen.getByRole('radio', { name: /Por cliente/ })).toBeChecked();
    expect(screen.getByLabelText('¿Desde qué importe?')).toHaveValue('');
  });

  it('explica una revisión caducada y recarga', async () => {
    const user = userEvent.setup();
    decideScopeMock.mockRejectedValueOnce({ code: 'stale', message: 'Caducado' });
    show(waiting());
    await approveButton();
    getRunMock.mockResolvedValue(
      makeRunDetails({ run: waiting(makeScoping({ revision: 2 })) }),
    );

    await user.click(await approveButton());

    expect(
      await screen.findByText(/El contenido ha cambiado desde que se mostró/),
    ).toBeInTheDocument();
    await waitFor(() => expect(getRunMock).toHaveBeenCalledTimes(2));
    decideScopeMock.mockResolvedValue(undefined);
    await user.click(await approveButton());
    expect(decideScopeMock).toHaveBeenLastCalledWith(
      'r1',
      expect.objectContaining({ revision: 2 }),
    );
  });

  it('tras aprobarlo, Documentos muestra «Alcance aprobado» mientras redacta', async () => {
    const user = userEvent.setup();
    show({
      ...waiting(
        makeScoping({
          decision: { alternative: 0, answers: ['30 euros', ''], comment: '' },
          amendments: ['Incluye Portugal'],
        }),
      ),
      phase: { name: 'drafting' },
    });

    await user.click(await screen.findByRole('tab', { name: 'Documentos' }));

    expect(screen.getByText('Alcance aprobado')).toBeInTheDocument();
    expect(screen.getByText('Por importe')).toBeInTheDocument();
    expect(screen.getByText('¿Desde qué importe?: 30 euros')).toBeInTheDocument();
    expect(
      screen.getByText('¿Qué países?: vale la suposición: solo España'),
    ).toBeInTheDocument();
    expect(screen.getByText('Incluye Portugal')).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });

  it('al estudiar el alcance muestra el modelo del redactor y lo que viene después', async () => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({ id: 'r1', depth: 'full', phase: { name: 'scoping' } }),
        working: true,
      }),
    );
    const view = render(RunView, { runId: 'r1' });

    expect(await screen.findByRole('button', { name: 'Pausar' })).toBeInTheDocument();
    expect(screen.getByText('claude-opus-5-6 con Claude')).toBeInTheDocument();
    expect(screen.getByText(/Después podrás decidir el alcance\./)).toBeInTheDocument();
    view.unmount();
  });
});
