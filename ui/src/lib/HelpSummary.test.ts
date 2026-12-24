import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import HelpSummary from './HelpSummary.svelte';
import { makeRun } from '../test/fixtures';

function helpRun(
  overrides: Parameters<typeof makeRun>[0] = {},
) {
  return makeRun({
    id: 'r1',
    phase: { name: 'needsHelp' },
    help: {
      reason: 'El modelo no está disponible.',
      detail: 'Primera línea.\nSegunda con <b>texto</b>.',
      resumePhase: { name: 'implementing', task: 0, attempt: 1 },
    },
    ...overrides,
  });
}

describe('HelpSummary', () => {
  it('muestra motivo como título, detalle como salida y pinta el HTML como texto', () => {
    render(HelpSummary, { run: helpRun() });
    expect(
      screen.getByRole('heading', { name: 'El modelo no está disponible.' }),
    ).toBeInTheDocument();
    const detail = screen.getByText(/Primera línea/);
    expect(detail.tagName).toBe('PRE');
    expect(detail.textContent).toContain('Segunda con <b>texto</b>.');
    expect(document.querySelector('b')).toBeNull();
  });

  it('si falló la preparación avisa y abre la configuración', async () => {
    const user = userEvent.setup();
    const onOpenProjectSettings = vi.fn();
    render(HelpSummary, {
      run: helpRun({
        help: {
          reason: 'Falló la preparación.',
          detail: 'npm ci',
          resumePhase: { name: 'preparing' },
        },
      }),
      onOpenProjectSettings,
    });
    expect(
      screen.getByText('Se usará la configuración actual del proyecto'),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: 'Abrir configuración del proyecto' }),
    );
    expect(onOpenProjectSettings).toHaveBeenCalledTimes(1);
  });

  it('no muestra el aviso de preparación en otras fases', () => {
    render(HelpSummary, { run: helpRun() });
    expect(
      screen.queryByText('Se usará la configuración actual del proyecto'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Abrir configuración del proyecto' }),
    ).not.toBeInTheDocument();
  });

  it('tolera una ejecución sin detalle guardado', () => {
    render(HelpSummary, { run: makeRun({ phase: { name: 'needsHelp' }, help: null }) });
    expect(
      screen.getByText('La ejecución necesita ayuda, pero no tiene detalle guardado.'),
    ).toBeInTheDocument();
  });
});
