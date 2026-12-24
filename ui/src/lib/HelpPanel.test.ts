import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import HelpPanel from './HelpPanel.svelte';
import { makeRun, defaultModels } from '../test/fixtures';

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
