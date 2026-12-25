import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ChecksList from './ChecksList.svelte';

describe('ChecksList', () => {
  it('muestra el título según la fuente, el estado y la salida desplegable de las fallidas', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const { container } = render(ChecksList, {
      source: 'baseline',
      checks: [
        {
          name: 'tests',
          passed: true,
          failedBefore: false,
          outputTail: 'todo bien',
          durationMs: 800,
        },
        {
          name: `lint ${payload}`,
          passed: false,
          failedBefore: true,
          outputTail: `sh: lint: command not found ${payload}`,
          durationMs: 5,
          timedOut: true,
        },
      ],
    });

    expect(screen.getByRole('heading', { name: 'Al empezar' })).toBeInTheDocument();
    expect(screen.getByText('tests')).toBeInTheDocument();
    expect(screen.getByText('Correcta')).toBeInTheDocument();
    expect(screen.getByText('800 ms')).toBeInTheDocument();
    expect(screen.getByText('Fallida')).toBeInTheDocument();
    expect(screen.getByText('Ya fallaba antes de la ejecución')).toBeInTheDocument();
    expect(screen.getByText('Agotó el tiempo')).toBeInTheDocument();

    const failed = container.querySelectorAll('li.check')[1];
    const details = failed.querySelector('details');
    expect(details).not.toBeNull();
    expect(within(details as HTMLElement).getByText('Ver salida')).toBeInTheDocument();
    expect(
      within(details as HTMLElement).getByText(
        `sh: lint: command not found ${payload}`,
      ),
    ).toBeInTheDocument();
    expect(failed.textContent).toContain(`lint ${payload}`);
    expect(container.querySelector('img')).toBeNull();
  });

  it('con el cambio usa su título y no muestra el botón de configuración', () => {
    render(ChecksList, {
      source: 'result',
      checks: [
        {
          name: 'tests',
          passed: true,
          failedBefore: false,
          outputTail: '',
          durationMs: 1200,
        },
      ],
      onOpenProjectSettings: vi.fn(),
    });
    expect(screen.getByRole('heading', { name: 'Con el cambio' })).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Abrir configuración del proyecto' }),
    ).not.toBeInTheDocument();
  });

  it('en las comprobaciones del inicio que fallan permite abrir la configuración', async () => {
    const user = userEvent.setup();
    const onOpenProjectSettings = vi.fn();
    render(ChecksList, {
      source: 'baseline',
      checks: [
        {
          name: 'lint',
          passed: false,
          failedBefore: false,
          outputTail: 'error',
          durationMs: 5,
        },
      ],
      onOpenProjectSettings,
    });
    await user.click(
      screen.getByRole('button', { name: 'Abrir configuración del proyecto' }),
    );
    expect(onOpenProjectSettings).toHaveBeenCalledTimes(1);
  });

  it('sin comprobaciones lo dice', () => {
    render(ChecksList, { source: 'result', checks: [] });
    expect(screen.getByText('Sin comprobaciones.')).toBeInTheDocument();
  });

  it('pendiente en marcha dice que se comprueban mientras se prepara la propuesta', () => {
    const { container } = render(ChecksList, {
      source: 'baseline',
      checks: [],
      pending: true,
    });
    expect(screen.getByRole('heading', { name: 'Al empezar' })).toBeInTheDocument();
    expect(
      screen.getByText('Se están comprobando mientras se prepara la propuesta.'),
    ).toBeInTheDocument();
    expect(screen.queryByText('Sin comprobaciones.')).not.toBeInTheDocument();
    expect(container.querySelector('ul.checks')).toBeNull();
  });

  it('pendiente en pausa dice que se comprobarán al continuar', () => {
    render(ChecksList, {
      source: 'baseline',
      checks: [],
      pending: true,
      waiting: true,
    });
    expect(
      screen.getByText('Se comprobarán al continuar.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Se están comprobando mientras se prepara la propuesta.'),
    ).not.toBeInTheDocument();
  });

  it('sin el campo y sin comprobaciones mantiene el texto de siempre', () => {
    render(ChecksList, { source: 'baseline', checks: [] });
    expect(screen.getByText('Sin comprobaciones.')).toBeInTheDocument();
    expect(
      screen.queryByText('Se están comprobando mientras se prepara la propuesta.'),
    ).not.toBeInTheDocument();
  });
});
