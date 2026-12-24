import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { makeRun, makeRunDetails } from '../test/fixtures';

const { getRunMock } = vi.hoisted(() => ({ getRunMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, getRun: getRunMock };
});

import RunView from './RunView.svelte';

beforeEach(() => {
  getRunMock.mockReset();
});

describe('RunView provisional', () => {
  it('muestra la petición y su estado', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ request: 'Añade envío gratis con <b>texto</b>' }),
        working: true,
      }),
    );

    render(RunView, { runId: 'r1' });

    expect(await screen.findByText('Añade envío gratis con <b>texto</b>')).toBeInTheDocument();
    expect(screen.getByText('Trabajando')).toBeInTheDocument();
    expect(screen.queryByText('<b>texto</b>', { selector: 'b' })).not.toBeInTheDocument();
    expect(getRunMock).toHaveBeenCalledWith('r1');
  });

  it('muestra En pausa y el último error si lo hay', async () => {
    getRunMock.mockResolvedValueOnce(
      makeRunDetails({
        run: makeRun({ phase: { name: 'implementing', task: 1, attempt: 1 } }),
        working: false,
        lastError: 'La comprobación falló.',
      }),
    );

    render(RunView, { runId: 'r1' });

    expect(await screen.findByText('En pausa')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('La comprobación falló.');
  });

  it('vuelve al proyecto y muestra el error de carga', async () => {
    const user = userEvent.setup();
    const onBack = vi.fn();
    getRunMock.mockRejectedValueOnce({
      code: 'notFound',
      message: 'No se encontró la ejecución.',
    });

    render(RunView, { runId: 'r1', onBack });

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se encontró la ejecución.',
    );
    await user.click(
      screen.getByRole('button', { name: 'Volver al proyecto' }),
    );
    expect(onBack).toHaveBeenCalledTimes(1);
  });
});
