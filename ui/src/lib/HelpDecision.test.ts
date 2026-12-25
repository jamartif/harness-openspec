import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import HelpDecision from './HelpDecision.svelte';
import { getRunDraft, setRunDraft } from './drafts';
import { resetModels } from './models.svelte';
import { defaultModelLists, defaultModels, makeRun } from '../test/fixtures';
import type { Models, Run, RunAgent } from './api';

const { listModelsMock } = vi.hoisted(() => ({ listModelsMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    listModels: listModelsMock,
  };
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

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

function helpRun(overrides: Parameters<typeof makeRun>[0] = {}): Run {
  return makeRun({
    id: 'r1',
    phase: { name: 'needsHelp' },
    models: defaultModels(),
    help: {
      reason: 'El modelo no está disponible.',
      detail: 'Detalle.',
      resumePhase: { name: 'implementing', task: 0, attempt: 1 },
    },
    ...overrides,
  });
}

beforeEach(() => {
  localStorage.clear();
  listModelsMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(defaultModelLists());
});

describe('HelpDecision', () => {
  it('reintenta con null si no cambian los modelos y desactiva mientras envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRetry = vi.fn().mockReturnValue(pending.promise);
    render(HelpDecision, { run: helpRun(), onRetry });

    expect(screen.getByText('Necesita tu ayuda')).toBeInTheDocument();
    expect(
      screen.queryByText('Se usarán los modelos que has cambiado.'),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Cambiar modelos' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    ).toBeInTheDocument();
    const retry = screen.getByRole('button', { name: 'Reintentar' });
    expect(retry).toHaveClass('turn');

    await user.click(retry);
    expect(onRetry).toHaveBeenCalledWith(null, null);
    expect(retry).toBeDisabled();
    expect(
      screen.getByRole('button', { name: 'Cambiar modelos' }),
    ).toBeDisabled();
    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(retry).not.toBeDisabled());
  });

  it('abre y cierra el formulario de modelos conservando lo cambiado y su nota', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: helpRun(), onRetry });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const first = screen.getByLabelText('CLI para redactar');
    await waitFor(() => expect(first).toHaveFocus());
    expect(screen.getByText('CLI para redactar')).not.toHaveClass(
      'visually-hidden',
    );
    expect(screen.getByLabelText('Modelo para implementar')).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cerrar' })).toBeInTheDocument();
    const retry = screen.getByRole('button', { name: 'Reintentar' });
    expect(retry).toHaveClass('turn');

    await user.selectOptions(
      screen.getByLabelText('CLI para implementar'),
      'claude',
    );
    const model = screen.getByLabelText('Modelo para implementar');
    expect(model).toHaveValue('');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'Sonnet 5.6' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'claude-sonnet-5-6');
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    const opener = screen.getByRole('button', { name: 'Cambiar modelos' });
    await waitFor(() => expect(opener).toHaveFocus());
    expect(screen.queryByLabelText('Modelo para implementar')).not.toBeInTheDocument();
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(
      {
        drafter: { cli: 'claude', model: 'claude-opus-5-6' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: { cli: 'claude', model: 'claude-sonnet-5-6' },
        escalation: null,
      },
      null,
    );

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    expect(screen.getByLabelText('CLI para implementar')).toHaveValue('claude');
    expect(screen.getByLabelText('Modelo para implementar')).toHaveValue(
      'claude-sonnet-5-6',
    );
    await user.selectOptions(
      screen.getByLabelText('CLI para implementar'),
      'opencode',
    );
    expect(screen.getByLabelText('Modelo para implementar')).toHaveValue('');
  });

  it('despliega el formulario y muestra los errores de campo junto a su campo', async () => {
    const user = userEvent.setup();
    const { rerender } = render(HelpDecision, {
      run: helpRun(),
      onRetry: vi.fn(),
    });
    await rerender({
      run: helpRun(),
      onRetry: vi.fn(),
      fieldErrors: {
        'models.implementer': 'Escribe un modelo para implementar.',
      },
    });
    await waitFor(() =>
      expect(screen.getByLabelText('Modelo para implementar')).toBeInTheDocument(),
    );
    const model = screen.getByLabelText('Modelo para implementar');
    const error = screen.getByText('Escribe un modelo para implementar.');
    expect(error).toHaveClass('field-error');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', error.id);
    expect(
      screen.getByText('Escribe un modelo para implementar.').closest('.field'),
    ).toBe(model.closest('.field'));
    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    expect(screen.queryByLabelText('Modelo para implementar')).not.toBeInTheDocument();
  });

  it('corrige la propuesta con comentario opcional, enfoca, conserva al fallar y limpia al enviar', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRevise = vi.fn().mockReturnValue(pending.promise);
    render(HelpDecision, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await waitFor(() => expect(textarea).toHaveFocus());
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();
    const send = screen.getByRole('button', { name: 'Enviar' });
    expect(send).toHaveClass('turn');

    await user.type(textarea, '  Revisa el diagnóstico  ');
    expect(getRunDraft('r1', 'comment:revise')).toBe('  Revisa el diagnóstico  ');
    await user.click(send);
    expect(onRevise).toHaveBeenCalledWith('Revisa el diagnóstico');
    expect(send).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled();

    pending.resolve(false);
    await flushMicrotasks();
    expect(textarea).toHaveValue('  Revisa el diagnóstico  ');
    expect(getRunDraft('r1', 'comment:revise')).toBe('  Revisa el diagnóstico  ');
    expect(screen.getByRole('button', { name: 'Enviar' })).not.toBeDisabled();

    onRevise.mockResolvedValueOnce(true);
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    await waitFor(() => expect(onRevise).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(getRunDraft('r1', 'comment:revise')).toBe(''));
    expect(
      screen.queryByLabelText(/Comentario para corregir la propuesta/),
    ).not.toBeInTheDocument();
  });

  it('permite corregir sin comentario y cancelar vuelve al botón que abrió', async () => {
    const user = userEvent.setup();
    const onRevise = vi.fn().mockResolvedValue(true);
    render(HelpDecision, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'Borrador');
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    const opener = screen.getByRole('button', {
      name: 'Corregir la propuesta',
    });
    await waitFor(() => expect(opener).toHaveFocus());
    await user.click(opener);
    expect(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    ).toHaveValue('Borrador');

    await user.clear(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    expect(onRevise).toHaveBeenCalledWith('');
  });

  it('no ofrece Corregir la propuesta si la ayuda no viene de implementar', () => {
    render(HelpDecision, {
      run: helpRun({
        help: {
          reason: 'Falló la preparación.',
          detail: 'npm ci',
          resumePhase: { name: 'preparing' },
        },
      }),
      onRetry: vi.fn(),
      onRevise: vi.fn(),
    });
    expect(
      screen.queryByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeInTheDocument();
  });

  it('conserva el comentario por ejecución y una respuesta tardía no borra el de otra', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRevise = vi.fn().mockReturnValue(pending.promise);
    const view = render(HelpDecision, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    await user.type(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
      'Comentario de r1',
    );
    await user.click(screen.getByRole('button', { name: 'Enviar' }));
    setRunDraft('r2', 'comment:revise', 'Comentario de r2');
    await view.rerender({
      run: helpRun({ id: 'r2' }),
      onRetry: vi.fn(),
      onRevise,
    });
    expect(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    ).toBeInTheDocument();

    pending.resolve(true);
    await flushMicrotasks();
    expect(getRunDraft('r1', 'comment:revise')).toBe('');
    expect(getRunDraft('r2', 'comment:revise')).toBe('Comentario de r2');
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    expect(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    ).toHaveValue('Comentario de r2');
  });

  it('desactiva con busy y reintenta con los modelos editados aunque el formulario esté plegado', async () => {
    const user = userEvent.setup();
    const models: Models = {
      drafter: { cli: 'claude', model: 'modelo-a' },
      reviewer: { cli: 'claude', model: 'modelo-b' },
      implementer: { cli: 'opencode', model: 'modelo-c' },
    };
    const onRetry = vi.fn().mockResolvedValue(true);
    const { rerender } = render(HelpDecision, {
      run: helpRun({ models }),
      onRetry,
    });
    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const model = screen.getByLabelText('Modelo para implementar');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'glm-5' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'opencode-go/glm-5');
    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(
      {
        drafter: { cli: 'claude', model: 'modelo-a' },
        reviewer: { cli: 'claude', model: 'modelo-b' },
        implementer: { cli: 'opencode', model: 'opencode-go/glm-5' },
        escalation: null,
      },
      null,
    );

    await rerender({
      run: helpRun({ models }),
      onRetry,
      busy: true,
    });
    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeDisabled();
  });
});

describe('HelpDecision: refuerzo y límite', () => {
  const escalation = { cli: 'claude', model: 'claude-sonnet-5-6' } as const;
  const escalated = () =>
    helpRun({ models: { ...defaultModels(), escalation: { ...escalation } } });

  it('conserva el refuerzo al reintentar con otro modelo sin tocarlo', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: escalated(), onRetry });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    expect(
      screen.getByRole('checkbox', { name: 'Usar un modelo de refuerzo' }),
    ).toBeChecked();
    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'claude-sonnet-5-6',
    );
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(onRetry.mock.calls[0][0].escalation).toEqual(escalation);
  });

  it('quitar el refuerzo cuenta como cambio y envía null', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: escalated(), onRetry });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await user.click(
      screen.getByRole('checkbox', { name: 'Usar un modelo de refuerzo' }),
    );
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(onRetry.mock.calls[0][0].escalation).toBeNull();
  });

  it('muestra el error del refuerzo junto a su campo', async () => {
    render(HelpDecision, {
      run: escalated(),
      onRetry: vi.fn(),
      fieldErrors: {
        'models.escalation': 'Elige un modelo distinto del que implementa.',
      },
    });

    const model = await screen.findByLabelText('Modelo para refuerzo');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(
      screen.getByText('Elige un modelo distinto del que implementa.'),
    ).toBeInTheDocument();
  });

  it('parada por el límite ofrece «Seguir» y no corregir la propuesta', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, {
      run: helpRun({
        help: {
          reason: 'La ejecución ha llegado a su límite de tokens',
          detail: 'Límite: 10.000. Usados: 12.000.',
          resumePhase: { name: 'implementing', task: 1, attempt: 1 },
          tokenLimit: true,
        },
      }),
      onRetry,
      onRevise: vi.fn(),
    });

    expect(
      screen.queryByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Reintentar' }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Seguir' }));
    expect(onRetry).toHaveBeenCalledWith(null, null);
  });
});

function runAgent(overrides: Partial<RunAgent> = {}): RunAgent {
  return {
    id: 'g1',
    name: 'Seguridad',
    kind: 'reviewer',
    paths: [],
    stages: ['diff'],
    choice: null,
    skills: [],
    hash: 'h1',
    ...overrides,
  };
}

describe('HelpDecision: agentes', () => {
  it('envía null para modelos y agentes si no cambia nada', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, {
      run: helpRun({ agents: [runAgent()] }),
      onRetry,
    });

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(null, null);
  });

  it('cambia el modelo de un agente y lo envía en la lista de agentes', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, {
      run: helpRun({ agents: [runAgent()] }),
      onRetry,
    });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const group = screen.getByRole('group', { name: 'Seguridad' });
    expect(
      within(group).getByRole('radio', { name: 'El de la función' }),
    ).toBeChecked();
    expect(within(group).getByRole('radio', { name: 'Otro' })).not.toBeChecked();

    await user.click(within(group).getByRole('radio', { name: 'Otro' }));
    const model = await within(group).findByLabelText('Modelo para revisar');
    await waitFor(() =>
      expect(
        within(model).getByRole('option', { name: 'Sonnet 5.6' }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(model, 'claude-sonnet-5-6');
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(null, [
      {
        id: 'g1',
        choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
      },
    ]);
  });

  it('muestra El de la función u Otro y permite seguir sin un agente', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    const agents = [
      runAgent(),
      runAgent({
        id: 'g2',
        name: 'Rendimiento',
        choice: {
          cli: 'claude',
          model: 'claude-sonnet-5-6',
          effort: 'high',
        },
        hash: 'h2',
      }),
    ];
    render(HelpDecision, {
      run: helpRun({ agents }),
      onRetry,
    });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    const seguridad = screen.getByRole('group', { name: 'Seguridad' });
    const rendimiento = screen.getByRole('group', { name: 'Rendimiento' });
    expect(
      within(rendimiento).getByRole('radio', { name: 'Otro' }),
    ).toBeChecked();
    expect(await within(rendimiento).findByLabelText('Modelo para revisar')).toHaveValue(
      'claude-sonnet-5-6',
    );

    await user.click(
      within(seguridad).getByRole('checkbox', {
        name: 'Seguir sin este agente',
      }),
    );
    expect(
      within(seguridad).queryByLabelText('Modelo para revisar'),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(null, [
      {
        id: 'g2',
        choice: {
          cli: 'claude',
          model: 'claude-sonnet-5-6',
          effort: 'high',
        },
      },
    ]);
  });

  it('un error en agents.<id> abre el formulario y se ve junto a su agente', async () => {
    render(HelpDecision, {
      run: helpRun({
        agents: [
          runAgent({
            choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
          }),
        ],
      }),
      onRetry: vi.fn(),
      fieldErrors: { 'agents.g1': 'Elige otro modelo.' },
    });

    const error = await screen.findByText('Elige otro modelo.');
    const fieldset = error.closest('fieldset')!;
    expect(fieldset).toHaveClass('agent-model');
    expect(within(fieldset).getByText('Seguridad')).toBeInTheDocument();
    const model = within(fieldset).getByLabelText('Modelo para revisar');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', error.id);
  });

  it('al cambiar de ejecución reinicia los agentes y cierra el formulario', async () => {
    const user = userEvent.setup();
    const view = render(HelpDecision, {
      run: helpRun({ agents: [runAgent()] }),
      onRetry: vi.fn(),
    });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await user.click(
      within(screen.getByRole('group', { name: 'Seguridad' })).getByRole(
        'checkbox',
        { name: 'Seguir sin este agente' },
      ),
    );
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    await view.rerender({
      run: helpRun({
        id: 'r2',
        agents: [runAgent({ id: 'g2', name: 'Rendimiento' })],
      }),
      onRetry: vi.fn(),
    });
    expect(screen.queryByLabelText('Modelo para revisar')).not.toBeInTheDocument();
    expect(
      screen.queryByText('Se usarán los modelos que has cambiado.'),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    expect(screen.queryByRole('group', { name: 'Seguridad' })).not.toBeInTheDocument();
    const group = screen.getByRole('group', { name: 'Rendimiento' });
    expect(
      within(group).getByRole('radio', { name: 'El de la función' }),
    ).toBeChecked();
    expect(
      within(group).getByRole('checkbox', { name: 'Seguir sin este agente' }),
    ).not.toBeChecked();
  });

  it('una ejecución antigua sin agentes no muestra el bloque de agentes', async () => {
    const user = userEvent.setup();
    render(HelpDecision, {
      run: helpRun(),
      onRetry: vi.fn(),
    });
    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    expect(
      screen.queryByRole('heading', { level: 3, name: 'Agentes' }),
    ).not.toBeInTheDocument();
  });
});
