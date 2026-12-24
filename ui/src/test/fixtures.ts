import type {
  CliModels,
  Models,
  Project,
  ProjectConfig,
  Run,
  RunDetails,
  RunSummary,
} from '../lib/api';

export function defaultModelLists(): CliModels[] {
  return [
    {
      cli: 'claude',
      models: [
        { id: 'claude-opus-5-6', name: 'Opus 5.6' },
        { id: 'claude-sonnet-5-6', name: 'Sonnet 5.6' },
      ],
      problem: null,
    },
    {
      cli: 'codex',
      models: [
        { id: 'gpt-5.2-codex', name: 'GPT-5.2-Codex' },
        { id: 'gpt-5.1-codex-mini', name: 'GPT-5.1-Codex-Mini' },
      ],
      problem: null,
    },
    {
      cli: 'copilot',
      models: [{ id: 'auto', name: 'Auto' }],
      problem: null,
    },
    {
      cli: 'opencode',
      models: [
        {
          id: 'opencode-go/deepseek-v4.1-flash',
          name: 'opencode-go/deepseek-v4.1-flash',
        },
        { id: 'opencode-go/glm-5', name: 'opencode-go/glm-5' },
        { id: 'otro-proveedor/modelo-x', name: 'otro-proveedor/modelo-x' },
      ],
      problem: null,
    },
  ];
}

export function defaultModels(): Models {
  return {
    drafter: { cli: 'claude', model: 'claude-opus-5-6' },
    reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
    implementer: { cli: 'opencode', model: 'opencode-go/deepseek-v4.1-flash' },
    escalation: null,
  };
}

export function makeConfig(overrides: Partial<ProjectConfig> = {}): ProjectConfig {
  return {
    repo: '/tmp/proyecto',
    baseBranch: 'main',
    setup: [],
    checks: [],
    checkTimeoutSecs: 1800,
    documents: [],
    documentExclusions: [],
    tokenLimit: null,
    ...overrides,
  };
}

export function makeProject(overrides: Partial<Project> = {}): Project {
  return {
    id: '20261224-101112-a1b2',
    name: 'proyecto',
    config: makeConfig(),
    models: defaultModels(),
    ...overrides,
  };
}

export function makeRunSummary(
  overrides: Partial<RunSummary> = {},
): RunSummary {
  return {
    id: '20261224-101112-a1b2',
    projectId: '20261224-101112-a1b2',
    createdAt: '2026-12-24T10:11:12Z',
    request: 'Añade envío gratis',
    title: null,
    phase: { name: 'awaitingSpec' },
    working: false,
    taskCount: 0,
    stopped: false,
    ...overrides,
  };
}

export function makeRun(overrides: Partial<Run> = {}): Run {
  return {
    id: '20261224-101112-a1b2',
    createdAt: '2026-12-24T10:11:12Z',
    request: 'Añade envío gratis',
    project: makeConfig(),
    models: defaultModels(),
    phase: { name: 'preparing' },
    baseCommit: null,
    head: null,
    archived: false,
    baseline: [],
    change: null,
    specReviews: [],
    diffReviews: [],
    specFeedback: null,
    redrafted: false,
    diffFixed: false,
    result: null,
    calls: [],
    help: null,
    ...overrides,
  };
}

export function makeRunDetails(
  overrides: Partial<RunDetails> = {},
): RunDetails {
  return {
    run: makeRun(),
    working: false,
    workingSince: null,
    lastError: null,
    ...overrides,
  };
}
