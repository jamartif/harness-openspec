import { describe, expect, it, vi } from 'vitest';
import type { AgentReport } from './api';

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

import { detectAgents } from './api';

const reports: AgentReport[] = [
  {
    id: 'claude',
    name: 'Claude',
    installed: true,
    path: '/usr/local/bin/claude',
    version: '2.1.352',
    session: 'signedIn',
    problem: null,
  },
  {
    id: 'codex',
    name: 'Codex',
    installed: true,
    path: '/usr/local/bin/codex',
    version: '0.179.0',
    session: 'signedOut',
    problem: null,
  },
  {
    id: 'copilot',
    name: 'GitHub Copilot',
    installed: false,
    path: null,
    version: null,
    session: 'unknown',
    problem: null,
  },
  {
    id: 'opencode',
    name: 'OpenCode',
    installed: true,
    path: '/usr/local/bin/opencode',
    version: '2.6.7',
    session: 'unknown',
    problem: 'timeout',
  },
];

describe('detectAgents', () => {
  it('invoca detect_agents y devuelve el informe', async () => {
    invokeMock.mockResolvedValueOnce(reports);

    const result = await detectAgents();

    expect(invokeMock).toHaveBeenCalledWith('detect_agents');
    expect(result).toEqual(reports);
  });

  it('propaga el rechazo de invoke', async () => {
    invokeMock.mockRejectedValueOnce(new Error('fallo'));

    await expect(detectAgents()).rejects.toThrow('fallo');
  });
});
