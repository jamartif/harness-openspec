import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { AgentReport } from './api';

const { detectAgentsMock } = vi.hoisted(() => ({
  detectAgentsMock: vi.fn(),
}));

vi.mock('./api', () => ({
  detectAgents: detectAgentsMock,
}));

import AgentPanel from './AgentPanel.svelte';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function baseReports(): AgentReport[] {
  return [
    {
      id: 'claude',
      name: 'Claude',
      installed: true,
      path: '/usr/local/bin/claude',
      version: '0.179.0',
      session: 'signedIn',
      problem: 'timeout',
    },
    {
      id: 'codex',
      name: 'Codex',
      installed: true,
      path: '/usr/local/bin/codex',
      version: null,
      session: 'signedOut',
      problem: 'failed',
    },
    {
      id: 'copilot',
      name: 'GitHub Copilot',
      installed: true,
      path: '/usr/local/bin/copilot',
      version: '1.2.3',
      session: 'unknown',
      problem: 'unrecognizedOutput',
    },
    {
      id: 'opencode',
      name: 'OpenCode',
      installed: false,
      path: null,
      version: null,
      session: 'unknown',
      problem: null,
    },
  ];
}

function entryFor(name: string): HTMLElement {
  const heading = screen.getByRole('heading', { name, level: 3 });
  const entry = heading.closest('li');
  if (!entry) throw new Error(`No se encontró la entrada de ${name}`);
  return entry;
}

function copyReports(reports: AgentReport[]): AgentReport[] {
  return reports.map((report) => ({ ...report }));
}

beforeEach(() => {
  detectAgentsMock.mockReset();
});

describe('AgentPanel', () => {
  it('muestra el título, el botón y el estado de comprobación en curso', async () => {
    const pending = deferred<AgentReport[]>();
    detectAgentsMock.mockReturnValueOnce(pending.promise);

    render(AgentPanel);

    expect(
      screen.getByRole('heading', { name: 'Agentes', level: 2 }),
    ).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent(
      'Comprobando agentes…',
    );
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(detectAgentsMock).toHaveBeenCalledTimes(1),
    );
  });

  it('muestra todos los textos de versión, sesión, avisos y no encontrado', async () => {
    detectAgentsMock.mockResolvedValueOnce(baseReports());

    render(AgentPanel);

    await screen.findByRole('heading', { name: 'Claude', level: 3 });

    const claude = entryFor('Claude');
    expect(within(claude).getByText('/usr/local/bin/claude')).toBeInTheDocument();
    expect(within(claude).getByText('Versión 0.179.0')).toBeInTheDocument();
    expect(within(claude).getByText('Sesión iniciada')).toBeInTheDocument();
    expect(
      within(claude).getByText('La consulta tardó demasiado'),
    ).toBeInTheDocument();

    const codex = entryFor('Codex');
    expect(within(codex).getByText('Versión desconocida')).toBeInTheDocument();
    expect(within(codex).getByText('Sesión no iniciada')).toBeInTheDocument();
    expect(within(codex).getByText('La consulta falló')).toBeInTheDocument();

    const copilot = entryFor('GitHub Copilot');
    expect(within(copilot).getByText('Versión 1.2.3')).toBeInTheDocument();
    expect(within(copilot).getByText('Sesión desconocida')).toBeInTheDocument();
    expect(
      within(copilot).getByText('Respuesta no reconocida'),
    ).toBeInTheDocument();

    const opencode = entryFor('OpenCode');
    expect(within(opencode).getByText('No encontrado')).toBeInTheDocument();
  });

  it('muestra las cuatro entradas en el orden Claude, Codex, GitHub Copilot y OpenCode', async () => {
    detectAgentsMock.mockResolvedValueOnce(baseReports());

    render(AgentPanel);

    await screen.findByRole('heading', { name: 'Claude', level: 3 });

    const headings = screen.getAllByRole('heading', { level: 3 });
    expect(headings.map((heading) => heading.textContent)).toEqual([
      'Claude',
      'Codex',
      'GitHub Copilot',
      'OpenCode',
    ]);

    const items = screen.getAllByRole('listitem');
    expect(items).toHaveLength(4);
  });

  it('muestra solo nombre y No encontrado para un agente no instalado', async () => {
    detectAgentsMock.mockResolvedValueOnce(baseReports());

    render(AgentPanel);

    await screen.findByRole('heading', { name: 'OpenCode', level: 3 });

    const opencode = entryFor('OpenCode');
    expect(
      within(opencode).getByRole('heading', { name: 'OpenCode', level: 3 }),
    ).toBeInTheDocument();
    expect(within(opencode).getByText('No encontrado')).toBeInTheDocument();
    expect(within(opencode).queryByText(/^Versión/)).not.toBeInTheDocument();
    expect(within(opencode).queryByText(/^Sesión/)).not.toBeInTheDocument();
    expect(within(opencode).queryByText(/^\//)).not.toBeInTheDocument();
    expect(
      within(opencode).queryByText('La consulta tardó demasiado'),
    ).not.toBeInTheDocument();
    expect(
      within(opencode).queryByText('La consulta falló'),
    ).not.toBeInTheDocument();
    expect(
      within(opencode).queryByText('Respuesta no reconocida'),
    ).not.toBeInTheDocument();
  });

  it('lanza la comprobación al montar con el botón desactivado mientras está en curso', async () => {
    const pending = deferred<AgentReport[]>();
    detectAgentsMock.mockReturnValueOnce(pending.promise);

    render(AgentPanel);

    await waitFor(() =>
      expect(detectAgentsMock).toHaveBeenCalledTimes(1),
    );
    expect(screen.getByRole('status')).toHaveTextContent(
      'Comprobando agentes…',
    );
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeDisabled();
  });

  it('no inicia otra comprobación si se pulsa el botón durante la carga', async () => {
    const user = userEvent.setup();
    const pending = deferred<AgentReport[]>();
    detectAgentsMock.mockReturnValueOnce(pending.promise);

    render(AgentPanel);

    await waitFor(() =>
      expect(detectAgentsMock).toHaveBeenCalledTimes(1),
    );
    const button = screen.getByRole('button', {
      name: 'Volver a comprobar',
    });
    await user.click(button);

    expect(detectAgentsMock).toHaveBeenCalledTimes(1);
    expect(button).toBeDisabled();
  });

  it('actualiza un agente de No encontrado a instalado al volver a comprobar', async () => {
    const user = userEvent.setup();
    const first = baseReports();
    const second = copyReports(first);
    const opencode = second[3];
    opencode.installed = true;
    opencode.path = '/home/user/.opencode/bin/opencode';
    opencode.version = '2.6.7';
    opencode.session = 'unknown';
    opencode.problem = null;

    detectAgentsMock.mockResolvedValueOnce(first);
    render(AgentPanel);

    await screen.findByRole('heading', { name: 'OpenCode', level: 3 });
    expect(within(entryFor('OpenCode')).getByText('No encontrado')).toBeInTheDocument();

    detectAgentsMock.mockResolvedValueOnce(second);
    await user.click(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    );

    await waitFor(() =>
      expect(
        within(entryFor('OpenCode')).queryByText('No encontrado'),
      ).not.toBeInTheDocument(),
    );
    const updated = entryFor('OpenCode');
    expect(
      within(updated).getByText('/home/user/.opencode/bin/opencode'),
    ).toBeInTheDocument();
    expect(within(updated).getByText('Versión 2.6.7')).toBeInTheDocument();
    expect(within(updated).getByText('Sesión desconocida')).toBeInTheDocument();
    expect(detectAgentsMock).toHaveBeenCalledTimes(2);
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeEnabled();
  });

  it('conserva los resultados visibles durante la repetición', async () => {
    const user = userEvent.setup();
    const first = baseReports();
    const pending = deferred<AgentReport[]>();

    detectAgentsMock.mockResolvedValueOnce(first);
    render(AgentPanel);

    await screen.findByRole('heading', { name: 'Claude', level: 3 });
    expect(within(entryFor('Claude')).getByText('Versión 0.179.0')).toBeInTheDocument();

    detectAgentsMock.mockReturnValueOnce(pending.promise);
    await user.click(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    );

    expect(screen.getByRole('status')).toHaveTextContent(
      'Comprobando agentes…',
    );
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeDisabled();
    expect(within(entryFor('Claude')).getByText('Versión 0.179.0')).toBeInTheDocument();
    expect(within(entryFor('OpenCode')).getByText('No encontrado')).toBeInTheDocument();

    pending.resolve(first);
    await waitFor(() =>
      expect(screen.queryByRole('status')).not.toBeInTheDocument(),
    );
  });

  it('muestra el error completo sin resultados anteriores y deja el botón disponible', async () => {
    detectAgentsMock.mockRejectedValueOnce(new Error('fallo interno'));

    render(AgentPanel);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      'No se pudieron comprobar los agentes. Inténtalo de nuevo.',
    );
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeEnabled();
    expect(screen.queryByRole('listitem')).not.toBeInTheDocument();
  });

  it('conserva los resultados anteriores cuando falla una comprobación', async () => {
    const user = userEvent.setup();
    const first = baseReports();

    detectAgentsMock.mockResolvedValueOnce(first);
    render(AgentPanel);

    await screen.findByRole('heading', { name: 'Claude', level: 3 });

    detectAgentsMock.mockRejectedValueOnce(new Error('fallo interno'));
    await user.click(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    );

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      'No se pudieron comprobar los agentes. Inténtalo de nuevo.',
    );
    expect(within(entryFor('Claude')).getByText('Versión 0.179.0')).toBeInTheDocument();
    expect(within(entryFor('OpenCode')).getByText('No encontrado')).toBeInTheDocument();
    expect(screen.getAllByRole('listitem')).toHaveLength(4);
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeEnabled();
  });

  it('no muestra el texto del error recibido', async () => {
    const received = 'detalle-secreto-del-error-123';
    detectAgentsMock.mockRejectedValueOnce(new Error(received));

    render(AgentPanel);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      'No se pudieron comprobar los agentes. Inténtalo de nuevo.',
    );
    expect(screen.queryByText(new RegExp(received))).not.toBeInTheDocument();
    expect(document.body.textContent).not.toContain(received);
  });

  it('hace desaparecer el aviso de error al empezar otra comprobación', async () => {
    const user = userEvent.setup();
    const pending = deferred<AgentReport[]>();

    detectAgentsMock.mockRejectedValueOnce(new Error('fallo interno'));
    render(AgentPanel);

    await screen.findByRole('alert');

    detectAgentsMock.mockReturnValueOnce(pending.promise);
    await user.click(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    );

    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent(
      'Comprobando agentes…',
    );
    expect(
      screen.getByRole('button', { name: 'Volver a comprobar' }),
    ).toBeDisabled();

    pending.resolve(baseReports());
    await screen.findByRole('heading', { name: 'Claude', level: 3 });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });
});
