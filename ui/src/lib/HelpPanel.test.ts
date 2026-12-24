import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import HelpPanel from './HelpPanel.svelte';
import { getRunDraft, setRunDraft } from './drafts';
import { makeRun, defaultModels } from '../test/fixtures';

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

function helpRun(overrides: Parameters<typeof makeRun>[0] = {}) {
  return makeRun({
    id: 'r1',
    phase: { name: 'needsHelp' },
    models: defaultModels(),
    help: {
      reason: 'El modelo no está disponible.',
      detail: 'Primera línea del detalle.\nSegunda línea con <b>texto</b>.',
      resumePhase: { name: 'implementing', task: 0, attempt: 1 },
    },
    ...overrides,
  });
}

beforeEach(() => {
  localStorage.clear();
});

describe('HelpPanel', () => {
  it('muestra motivo y detalle completo, y reintenta con null si no cambian los modelos', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpPanel, { run: helpRun(), onRetry });

    expect(screen.getByText('El modelo no está disponible.')).toBeInTheDocument();
    const detail = screen.getByText(/Primera línea del detalle/);
    expect(detail.tagName).toBe('PRE');
    expect(detail.textContent).toContain(
      'Segunda línea con <b>texto</b>.',
    );
    expect(document.querySelector('b')).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenCalledWith(null);
  });

  it('reintenta con los modelos editados', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpPanel, { run: helpRun(), onRetry });

    await user.selectOptions(
      screen.getByLabelText('CLI para implementar'),
      'claude',
    );
    const model = screen.getByLabelText('Modelo para implementar');
    await user.clear(model);
    await user.type(model, 'modelo-nuevo');
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(onRetry).toHaveBeenCalledWith({
      drafter: { cli: 'claude', model: 'claude-opus-5-6' },
      reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
      implementer: { cli: 'claude', model: 'modelo-nuevo' },
    });
  });

  it('muestra los errores de modelos junto a su campo', () => {
    render(HelpPanel, {
      run: helpRun(),
      fieldErrors: {
        'models.implementer': 'Escribe un modelo para implementar.',
      },
      onRetry: vi.fn(),
    });

    const model = screen.getByLabelText('Modelo para implementar');
    const error = screen.getByText('Escribe un modelo para implementar.');
    expect(error).toHaveClass('field-error');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', error.id);
    expect(
      within(model.closest('.field')!).getByText(
        'Escribe un modelo para implementar.',
      ),
    ).toBeInTheDocument();
  });

  it('si falló la preparación avisa de la configuración actual y permite abrirla', async () => {
    const user = userEvent.setup();
    const onOpenSettings = vi.fn();
    render(HelpPanel, {
      run: helpRun({
        help: {
          reason: 'Falló la preparación.',
          detail: 'npm ci',
          resumePhase: { name: 'preparing' },
        },
      }),
      onRetry: vi.fn(),
      onOpenSettings,
    });

    expect(
      screen.getByText('Se usará la configuración actual del proyecto'),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: /configuración del proyecto/i }),
    );
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it('no muestra el aviso de preparación en otras fases', () => {
    render(HelpPanel, { run: helpRun(), onRetry: vi.fn() });
    expect(
      screen.queryByText('Se usará la configuración actual del proyecto'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /configuración del proyecto/i }),
    ).not.toBeInTheDocument();
  });

  it('muestra comentario y Corregir la propuesta solo si resumePhase es implementing', () => {
    const first = render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise: vi.fn(),
    });
    expect(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    ).toBeInTheDocument();
    first.unmount();

    render(HelpPanel, {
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
      screen.queryByLabelText(/Comentario para corregir la propuesta/),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeInTheDocument();
  });

  it('corrige la propuesta con comentario opcional, desactiva ambos botones y limpia el borrador al enviar', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRevise = vi.fn().mockReturnValue(pending.promise);
    render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    const retry = screen.getByRole('button', { name: 'Reintentar' });
    const revise = screen.getByRole('button', { name: 'Corregir la propuesta' });
    await user.type(textarea, '  Revisa el diagnóstico  ');
    expect(getRunDraft('r1', 'comment:revise')).toBe(
      '  Revisa el diagnóstico  ',
    );

    await user.click(revise);
    expect(onRevise).toHaveBeenCalledWith('Revisa el diagnóstico');
    expect(retry).toBeDisabled();
    expect(revise).toBeDisabled();

    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(textarea).toHaveValue(''));
    expect(getRunDraft('r1', 'comment:revise')).toBe('');
    expect(retry).not.toBeDisabled();
    expect(revise).not.toBeDisabled();
  });

  it('permite corregir la propuesta sin comentario', async () => {
    const user = userEvent.setup();
    const onRevise = vi.fn().mockResolvedValue(true);
    render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    expect(onRevise).toHaveBeenCalledWith('');
  });

  it('conserva el comentario y el borrador si falla Corregir la propuesta', async () => {
    const user = userEvent.setup();
    const onRevise = vi.fn().mockResolvedValue(false);
    render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    await user.type(textarea, 'El test no reproduce el bug');
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    await waitFor(() => expect(onRevise).toHaveBeenCalledTimes(1));
    expect(textarea).toHaveValue('El test no reproduce el bug');
    expect(getRunDraft('r1', 'comment:revise')).toBe(
      'El test no reproduce el bug',
    );
    expect(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    ).not.toBeDisabled();
  });

  it('conserva el comentario como borrador local por ejecución', async () => {
    const user = userEvent.setup();
    const first = render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise: vi.fn(),
    });
    await user.type(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
      'Comentario de r1',
    );
    first.unmount();

    const second = render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise: vi.fn(),
    });
    expect(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    ).toHaveValue('Comentario de r1');
    second.unmount();

    render(HelpPanel, {
      run: helpRun({ id: 'r2' }),
      onRetry: vi.fn(),
      onRevise: vi.fn(),
    });
    expect(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
    ).toHaveValue('');
  });

  it('una respuesta tardía no borra el borrador de otra ejecución', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onRevise = vi.fn().mockReturnValue(pending.promise);
    const view = render(HelpPanel, {
      run: helpRun(),
      onRetry: vi.fn(),
      onRevise,
    });

    await user.type(
      screen.getByLabelText(/Comentario para corregir la propuesta/),
      'Comentario de r1',
    );
    await user.click(
      screen.getByRole('button', { name: 'Corregir la propuesta' }),
    );
    setRunDraft('r2', 'comment:revise', 'Comentario de r2');
    await view.rerender({
      run: helpRun({ id: 'r2' }),
      onRetry: vi.fn(),
      onRevise,
    });
    const textarea = screen.getByLabelText(
      /Comentario para corregir la propuesta/,
    );
    expect(textarea).toHaveValue('Comentario de r2');

    pending.resolve(true);
    await flushMicrotasks();
    expect(textarea).toHaveValue('Comentario de r2');
    expect(getRunDraft('r2', 'comment:revise')).toBe('Comentario de r2');
    expect(getRunDraft('r1', 'comment:revise')).toBe('');
  });

  it('desactiva Reintentar mientras se envía y pinta HTML como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(HelpPanel, {
      run: helpRun({
        help: {
          reason: payload,
          detail: payload,
          resumePhase: { name: 'implementing', task: 0, attempt: 1 },
        },
      }),
      busy: true,
      error: `Error ${payload}`,
      onRetry: vi.fn(),
    });

    expect(screen.getByRole('button', { name: 'Reintentar' })).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent(`Error ${payload}`);
    expect(screen.getAllByText(payload).length).toBeGreaterThanOrEqual(2);
    expect(document.querySelector('img')).toBeNull();
  });
});
