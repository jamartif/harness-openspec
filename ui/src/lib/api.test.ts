import { describe, expect, it, vi } from 'vitest';
import type { AgentReport } from './api';

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

import { CLI_NAMES, detectAgents, listModels } from './api';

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

describe('listModels', () => {
  it('invoca list_models y devuelve las listas por CLI', async () => {
    const lists = [
      {
        cli: 'claude' as const,
        models: [{ id: 'claude-opus-5-6', name: 'Opus 5.6' }],
        problem: null,
      },
      {
        cli: 'opencode' as const,
        models: [],
        problem: 'timeout' as const,
      },
    ];
    invokeMock.mockResolvedValueOnce(lists);

    const result = await listModels();

    expect(invokeMock).toHaveBeenCalledWith('list_models');
    expect(result).toEqual(lists);
  });

  it('propaga el rechazo de invoke', async () => {
    invokeMock.mockRejectedValueOnce(new Error('fallo'));

    await expect(listModels()).rejects.toThrow('fallo');
  });
});

describe('CLI_NAMES', () => {
  it('nombra las cuatro CLI en orden', () => {
    expect(Object.entries(CLI_NAMES)).toEqual([
      ['claude', 'Claude'],
      ['codex', 'Codex'],
      ['copilot', 'GitHub Copilot'],
      ['opencode', 'OpenCode'],
    ]);
  });
});
