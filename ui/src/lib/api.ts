import { invoke } from '@tauri-apps/api/core';

export type AgentId = 'claude' | 'codex' | 'copilot' | 'opencode';

export type AgentSession = 'signedIn' | 'signedOut' | 'unknown';

export type AgentProblem = 'timeout' | 'failed' | 'unrecognizedOutput';

export type AgentReport = {
  id: AgentId;
  name: string;
  installed: boolean;
  path: string | null;
  version: string | null;
  session: AgentSession;
  problem: AgentProblem | null;
};

export async function detectAgents(): Promise<AgentReport[]> {
  return invoke<AgentReport[]>('detect_agents');
}
