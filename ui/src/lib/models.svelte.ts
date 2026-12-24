import { listModels, type CliModels } from './api';

const ALL_CLIS: readonly CliModels['cli'][] = [
  'claude',
  'codex',
  'copilot',
  'opencode',
];

export const modelsState = $state<{
  loading: boolean;
  commandFailed: boolean;
  clis: CliModels[];
}>({
  loading: false,
  commandFailed: false,
  clis: [],
});

let inFlight: Promise<void> | null = null;
let requestId = 0;

function allResolved(clis: CliModels[]): boolean {
  return ALL_CLIS.every((cli) => {
    const entry = clis.find((item) => item.cli === cli);
    return (
      entry !== undefined &&
      (entry.problem === null || entry.problem === 'notInstalled')
    );
  });
}

function mergeModels(previous: CliModels[], incoming: CliModels[]): CliModels[] {
  return incoming.map((entry) => {
    const models = [...entry.models];
    if (entry.problem !== null) {
      const old = previous.find((item) => item.cli === entry.cli);
      if (old && old.models.length > 0) {
        return { ...entry, models: [...old.models] };
      }
    }
    return { ...entry, models };
  });
}

export function resetModels(): void {
  requestId += 1;
  inFlight = null;
  modelsState.loading = false;
  modelsState.commandFailed = false;
  modelsState.clis = [];
}

export function reloadModels(): Promise<void> {
  if (inFlight) return inFlight;
  const id = ++requestId;
  modelsState.loading = true;
  const pending = (async () => {
    try {
      const result = await listModels();
      if (id !== requestId) return;
      modelsState.clis = mergeModels(modelsState.clis, result);
      modelsState.commandFailed = false;
    } catch {
      if (id !== requestId) return;
      modelsState.commandFailed = true;
    } finally {
      if (id === requestId) {
        modelsState.loading = false;
        inFlight = null;
      }
    }
  })();
  inFlight = pending;
  return pending;
}

export function loadModels(): Promise<void> {
  if (inFlight) return inFlight;
  if (allResolved(modelsState.clis)) return Promise.resolve();
  return reloadModels();
}
