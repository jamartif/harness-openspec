import { invoke } from '@tauri-apps/api/core';
import { knownFix } from './checkFix';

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

export type ExecCli = 'claude' | 'codex' | 'copilot' | 'opencode';

export const CLI_NAMES: Record<ExecCli, string> = {
  claude: 'Claude',
  codex: 'Codex',
  copilot: 'GitHub Copilot',
  opencode: 'OpenCode',
};

export type Role = 'drafter' | 'reviewer' | 'implementer';

export type ModelChoice = {
  cli: ExecCli;
  model: string;
  effort?: string | null;
};

export type Models = {
  drafter: ModelChoice;
  reviewer: ModelChoice;
  implementer: ModelChoice;
  escalation?: ModelChoice | null;
};

export type ModelOption = {
  id: string;
  name: string;
  efforts?: string[] | null;
  defaultEffort?: string | null;
};

export type ModelsProblem = 'notInstalled' | 'timeout' | 'failed';

export type CliModels = {
  cli: ExecCli;
  models: ModelOption[];
  problem: ModelsProblem | null;
};

export type Check = {
  name: string;
  command: string;
  fix?: string;
};

export type ProjectConfig = {
  repo: string;
  baseBranch: string;
  setup: string[];
  checks: Check[];
  checkTimeoutSecs: number;
  documents: string[];
  documentExclusions: string[];
  tokenLimit?: number | null;
};

export type UnreadableReason =
  | 'missingFolder'
  | 'denied'
  | 'scanned'
  | 'locked'
  | 'damaged'
  | 'tooBig'
  | 'timeout'
  | 'limit';

export type UnreadableDocument = {
  path: string;
  reason: UnreadableReason;
};

export type DocumentsReport = {
  files: number;
  unreadable: UnreadableDocument[];
  unmatchedExclusions: string[];
};

export type SkillOriginKind =
  | 'claude'
  | 'codex'
  | 'copilot'
  | 'opencode'
  | 'shared'
  | 'plugin'
  | 'repository'
  | 'own';

export type SkillOrigin = {
  kind: SkillOriginKind;
  label: string;
};

export type SkillWarning = 'commands' | 'tools' | 'files';

export type SkillProblem = 'unreadable' | 'tooLarge' | 'empty';

export type AgentKind = 'implementer' | 'reviewer';

export type ReviewStage = 'spec' | 'diff';

export type AgentTemplate = {
  id: string;
  name: string;
  description: string;
  origin: SkillOrigin;
  location: string;
  instructions: string;
  warnings: SkillWarning[];
  problem: SkillProblem | null;
};

export type ProjectAgent = {
  id: string;
  name: string;
  instructions: string;
  kind: AgentKind;
  paths: string[];
  stages: ReviewStage[];
  choice: ModelChoice | null;
  skills: string[];
};

export type AgentInput = {
  id: string | null;
  name: string;
  instructions: string;
  kind: AgentKind;
  paths: string[];
  stages: ReviewStage[];
  choice: ModelChoice | null;
  skills: string[];
};

export type RunAgent = {
  id: string;
  name: string;
  kind: AgentKind;
  paths: string[];
  stages: ReviewStage[];
  choice: ModelChoice | null;
  skills: string[];
  hash: string;
};

export type AgentOverride = {
  id: string;
  choice: ModelChoice | null;
};

export type SkillInfo = {
  id: string;
  name: string;
  description: string;
  origin: SkillOrigin;
  location: string;
  hash: string;
  instructionsChars: number;
  documentsChars: number;
  documents: string[];
  documentsTooLarge: boolean;
  omitted: string[];
  omittedCount: number;
  warnings: SkillWarning[];
  problem: SkillProblem | null;
};

export type SkillDocument = {
  path: string;
  text: string;
};

export type SkillSnapshot = {
  name: string;
  description: string;
  instructions: string;
  documents: SkillDocument[];
};

export type ActiveSkill = {
  id: string;
  name: string;
  description: string;
  origin: SkillOrigin;
  hash: string;
  roles: Role[];
  includeDocuments: boolean;
  instructionsChars: number;
  documentsChars: number;
};

export type SkillStatus = 'current' | 'changed' | 'missing';

export type ProjectSkill = ActiveSkill & {
  status: SkillStatus;
};

export type ProjectSkills = {
  available: SkillInfo[];
  active: ProjectSkill[];
};

export type SkillReadVersion = 'available' | 'active';

export type RunSkill = {
  id: string;
  name: string;
  origin: SkillOrigin;
  hash: string;
  roles: Role[];
  includeDocuments: boolean;
};

export type AzureTarget = {
  organization: string;
  project: string;
  baseUrl?: string | null;
};

export type JiraTarget = {
  site: string;
  projectKey: string;
  email: string;
  cloudId?: string | null;
  baseUrl?: string | null;
};

export type WorkItemProvider = 'azuredevops' | 'jira';

export type WorkItemsConnection = {
  label: string;
  webUrl: string;
  email: string | null;
};

export type WorkItemsStatus = {
  configured: WorkItemsConnection | null;
  hasToken: boolean;
  suggestedUrl: string | null;
};

export type SuggestedKind = 'change' | 'bug';

export type WorkItemSummary = {
  id: number;
  key: string;
  title: string;
  itemType: string;
  state: string;
  assignedTo: string | null;
  suggestedKind: SuggestedKind;
  webUrl: string;
};

export type WorkItemLink = {
  label: string;
  url: string;
};

export type WorkItemAttachment = {
  name: string;
  sizeBytes: number | null;
};

export type WorkItem = {
  provider: WorkItemProvider;
  id: number;
  key: string;
  title: string;
  itemType: string;
  state: string;
  assignedTo: string | null;
  suggestedKind: SuggestedKind;
  description: string;
  reproSteps: string;
  acceptanceCriteria: string;
  tags: string[];
  webUrl: string;
  links: WorkItemLink[];
  attachments: WorkItemAttachment[];
};

export type ImportedWorkItem = {
  item: WorkItem;
  requestText: string;
};

export type Project = {
  id: string;
  name: string;
  config: ProjectConfig;
  models: Models;
  fresh?: boolean;
  skills?: ActiveSkill[];
  agents?: ProjectAgent[];
  azureDevops?: AzureTarget | null;
  jira?: JiraTarget | null;
};

export type Phase =
  | { name: 'preparing' }
  | { name: 'scoping' }
  | { name: 'awaitingScope' }
  | { name: 'drafting' }
  | { name: 'reviewingSpec' }
  | { name: 'awaitingSpec' }
  | { name: 'implementing'; task: number; attempt: number }
  | { name: 'reviewingDiff' }
  | { name: 'awaitingResult' }
  | { name: 'delivering' }
  | { name: 'delivered' }
  | { name: 'discarded' }
  | { name: 'needsHelp' };

export type ChangeStatus = 'added' | 'modified' | 'deleted' | 'renamed';

export type ChangedFile = {
  path: string;
  status: ChangeStatus;
  oldPath: string | null;
  onlyAdditions: boolean;
  binary: boolean;
};

export type RunKind = 'change' | 'bug' | 'project';

export type Depth = 'quick' | 'full';

export type Alternative = {
  name: string;
  description: string;
  tradeoffs: string;
};

export type ScopeQuestion = { question: string; assumption: string };

export type ScopeProposal = {
  goal: string;
  included: string[];
  excluded: string[];
  alternatives: Alternative[];
  recommended: number;
  questions: ScopeQuestion[];
};

export type ScopeDecision = {
  alternative: number;
  answers: string[];
  comment: string;
};

export type Scoping = {
  revision: number;
  proposal: ScopeProposal;
  decision?: ScopeDecision | null;
  feedback?: string | null;
  amendments?: string[];
};

export type ScopeInput =
  | ({ kind: 'approve'; revision: number } & ScopeDecision)
  | { kind: 'requestChanges'; revision: number; comment: string };

export type Diagnosis = {
  expected: string;
  observed: string;
  cause: string;
};

export type CheckResult = {
  name: string;
  passed: boolean;
  failedBefore: boolean;
  outputTail: string;
  durationMs: number;
  timedOut?: boolean;
};

export type Reproduction = {
  checks: CheckResult[];
  commit: string;
  testFiles: string[];
  files: string[];
};

export type FindingRef = {
  quote: string;
  problem: string;
};

export type Finding = {
  blocking: boolean;
  quote: string;
  problem: string;
  suggestion: string;
  since?: number;
  dismissed?: boolean;
};

export type ResolvedFinding = {
  problem: string;
  blocking: boolean;
  since: number;
  note: string;
};

export type ReviewKind =
  | 'comprehension'
  | 'simplicity'
  | 'design'
  | 'readiness'
  | 'diff'
  | 'custom';

export type Review = {
  kind: ReviewKind;
  round: number;
  summary: string;
  findings: Finding[];
  agent?: string | null;
  commit?: string;
  resolved?: ResolvedFinding[];
};

export type Task = {
  title: string;
  instructions: string;
  files: string[];
  commit: string | null;
  lastFailure: string | null;
  reproduces?: string[];
  mayEditReproduction?: boolean;
  agent?: string | null;
};

export type Overview = {
  why: string;
  what: string;
};

export type Change = {
  id: string;
  title: string;
  skipSpecs: boolean;
  openQuestions: string[];
  unverified?: string[];
  tasks: Task[];
  diagnosis?: Diagnosis | null;
  noReproductionReason?: string | null;
  overview?: Overview | null;
  sources?: { id: string; use: string }[];
  conflicts?: string[];
};

export type ResultSummary = {
  files: ChangedFile[];
  modifiedTests: string[];
  extendedTests: string[];
  checks: CheckResult[];
  reproductionChanged?: boolean;
};

export type Usage = {
  costUsd: number | null;
  inputTokens: number | null;
  outputTokens: number | null;
  model?: string | null;
};

export type CallRecord = {
  role: Role;
  choice: ModelChoice;
  usage: Usage;
  durationMs: number;
  ok: boolean;
  agent?: string | null;
};

export type Feedback = {
  comment: string;
  afterCode: boolean;
};

export type Help = {
  reason: string;
  detail: string;
  resumePhase: Phase;
  tokenLimit?: boolean;
};

export type AttemptRecord = {
  choice: ModelChoice;
  implementer: ModelChoice;
  attempt: number;
  escalated: boolean;
  passed: boolean;
};

export type KnowledgeFragment = {
  id: string;
  path: string;
  section: string | null;
  page: number | null;
  text: string;
};

export type Knowledge = {
  feedback: string | null;
  files: number;
  unreadable: UnreadableDocument[];
  queries: string[];
  fragments: KnowledgeFragment[];
};

export type Remote = {
  name: string;
  url: string;
};

export type PushedLinks = {
  branch: string;
  pullRequest: string;
};

export type Pushed = {
  remote: string;
  commit: string;
  at: string;
  links: PushedLinks | null;
};

export type PullRequestInfo = {
  number: number;
  url: string;
  state: 'open' | 'closed' | 'merged';
  draft: boolean;
  review?: 'approved' | 'changesRequested' | 'required' | null;
  checks: {
    passed: number;
    pending: number;
    failed: string[];
  };
  repo: string;
  checkedAt: string;
};

export type PullRequestDraft = {
  title: string;
  body: string;
  repo: string;
  base: string;
  head: string;
  problem: 'notInstalled' | null;
};

export type Correction = {
  runId: string;
  remote: string;
  repo: string;
  number: number;
  url: string;
  branch: string;
};

export type PullCommentReply = {
  author: string | null;
  body: string;
};

export type PullComment = {
  id: string;
  kind: 'thread' | 'review' | 'comment';
  author: string | null;
  body: string;
  path: string | null;
  line: number | null;
  outdated: boolean;
  url: string;
  at: string | null;
  replies: PullCommentReply[];
};

export type FailedCheck = {
  id: string;
  name: string;
  workflow: string | null;
  summary: string | null;
  log: string | null;
  logError: boolean;
  url: string;
};

export type PullComments = {
  number: number;
  repo: string;
  upToDate: boolean;
  truncated: boolean;
  open: boolean;
  comments: PullComment[];
  failedChecks?: FailedCheck[];
  checksPending?: boolean;
};

export type PushedLinkTarget = keyof PushedLinks;

export type Run = {
  id: string;
  createdAt: string;
  request: string;
  kind?: RunKind;
  depth?: Depth;
  scoping?: Scoping | null;
  project: ProjectConfig;
  models: Models;
  phase: Phase;
  baseCommit: string | null;
  head: string | null;
  archived: boolean;
  baseline: CheckResult[];
  baselinePending?: boolean;
  change: Change | null;
  specReviews: Review[];
  diffReviews: Review[];
  specFeedback: Feedback | null;
  redrafted: boolean;
  specUnreviewed?: boolean;
  diffFixed: boolean;
  result: ResultSummary | null;
  reproduction?: Reproduction | null;
  knowledge?: Knowledge | null;
  attempts?: AttemptRecord[];
  attemptsComplete?: boolean;
  tokensAccepted?: number;
  calls: CallRecord[];
  help: Help | null;
  pushed?: Pushed | null;
  pullRequest?: PullRequestInfo | null;
  corrects?: Correction | null;
  skills?: RunSkill[];
  agents?: RunAgent[];
};

export type ImplementerUsage = {
  choice: ModelChoice;
  runs: number;
  delivered: number;
  tasks: number;
  firstTry: number;
  escalated: number;
  blocking: number;
  calls: number;
  tokens: number;
  callsWithoutTokens: number;
  costUsd: number | null;
  callsWithoutCost: number;
};

export type ModelUsage = {
  role: Role;
  choice: ModelChoice;
  calls: number;
  failed: number;
  inputTokens: number;
  outputTokens: number;
  callsWithoutTokens: number;
  costUsd: number | null;
  callsWithoutCost: number;
  durationMs: number;
};

export type UsageReport = {
  runs: number;
  mixedRuns: number;
  implementers: ImplementerUsage[];
  models: ModelUsage[];
};

export type ProjectUsage = {
  report: UsageReport;
  warnings: string[];
};

export type DifferenceKind = 'missing' | 'deviation';

export type DriftPriority = 'high' | 'medium' | 'low';

export type DriftAction = 'code' | 'spec';

export type DriftEvidence = { path: string; quote: string };

export type Difference = {
  requirement: string;
  kind: DifferenceKind;
  priority: DriftPriority;
  summary: string;
  evidence: DriftEvidence[];
  action: DriftAction;
};

export type CapabilityDrift = {
  name: string;
  requirements: number;
  error: string | null;
  differences: Difference[];
};

export type DriftReport = {
  createdAt: string;
  branch: string;
  commit: string;
  choice: ModelChoice;
  capabilities: CapabilityDrift[];
  calls: CallRecord[];
};

export type DriftState = {
  working: boolean;
  done: number;
  total: number;
  report: DriftReport | null;
  stale: boolean;
  lastError: string | null;
};

export type EventKind = 'info' | 'warning' | 'error';

export type RunEvent = {
  at: string;
  kind: EventKind;
  message: string;
};

export type Document = {
  path: string;
  content: string;
};

export type SpecChangeKind = 'modified' | 'removed';

export type SpecChange = {
  capability: string;
  requirement: string;
  kind: SpecChangeKind;
  before: string;
  after: string;
};

export type ApprovalView = {
  run: Run;
  tree: string;
  documents: Document[];
  patch: string | null;
  specChanges?: SpecChange[];
};

export type RunSummary = {
  id: string;
  projectId: string;
  createdAt: string;
  request: string;
  title: string | null;
  kind?: RunKind;
  depth?: Depth;
  phase: Phase;
  working: boolean;
  taskCount: number;
  stopped: boolean;
};

export type RunList = {
  items: RunSummary[];
  warnings: string[];
};

export type RunDetails = {
  run: Run;
  working: boolean;
  workingSince: string | null;
  lastError: string | null;
  pushing?: boolean;
};

export type RunEvents = {
  events: RunEvent[];
  total: number;
};

export type AddProjectResult = {
  project: Project;
  existing: boolean;
};

export type ProjectBranches = {
  branches: string[];
  current: string | null;
};

export type CommandSuggestion = {
  setup: string[];
  checks: Check[];
};

export type Decision =
  | { kind: 'approve'; tree: string }
  | { kind: 'review'; tree: string }
  | {
      kind: 'requestChanges';
      tree: string;
      comment: string;
      scope: 'code' | 'spec';
      skipReview?: boolean;
    };

export type ErrorCode =
  | 'busy'
  | 'stale'
  | 'wrongPhase'
  | 'notFound'
  | 'invalid'
  | 'other';

export type AppError = {
  code: ErrorCode;
  message: string;
  fields?: Record<string, string>;
};

const ERROR_CODES: readonly ErrorCode[] = [
  'busy',
  'stale',
  'wrongPhase',
  'notFound',
  'invalid',
  'other',
];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

export function toAppError(error: unknown): AppError {
  if (isRecord(error)) {
    const code =
      typeof error.code === 'string' &&
      (ERROR_CODES as readonly string[]).includes(error.code)
        ? (error.code as ErrorCode)
        : 'other';
    const message =
      typeof error.message === 'string' && error.message.trim() !== ''
        ? error.message
        : 'Ha ocurrido un error inesperado.';
    if (isRecord(error.fields)) {
      const entries = Object.entries(error.fields).filter(
        (entry): entry is [string, string] => typeof entry[1] === 'string',
      );
      if (entries.length > 0) {
        return { code, message, fields: Object.fromEntries(entries) };
      }
    }
    return { code, message };
  }
  if (typeof error === 'string' && error.trim() !== '') {
    return { code: 'other', message: error };
  }
  return { code: 'other', message: 'Ha ocurrido un error inesperado.' };
}

async function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  try {
    return args === undefined
      ? await invoke<T>(command)
      : await invoke<T>(command, args);
  } catch (error) {
    throw toAppError(error);
  }
}

export async function detectAgents(): Promise<AgentReport[]> {
  return invoke<AgentReport[]>('detect_agents');
}

export async function listModels(): Promise<CliModels[]> {
  return invoke<CliModels[]>('list_models');
}

export async function listProjects(): Promise<Project[]> {
  return call<Project[]>('list_projects');
}

export async function pickFolder(): Promise<string | null> {
  return call<string | null>('pick_folder');
}

export async function addProject(path: string): Promise<AddProjectResult> {
  return call<AddProjectResult>('add_project', { path });
}

export async function createProject(
  parent: string,
  name: string,
): Promise<Project> {
  return call<Project>('create_project', { parent, name });
}

export async function createRepository(
  id: string,
  name: string,
): Promise<void> {
  return call<void>('create_repository', { id, name });
}

export async function projectBranches(id: string): Promise<ProjectBranches> {
  return call<ProjectBranches>('project_branches', { id });
}

export async function suggestCommands(id: string): Promise<CommandSuggestion> {
  const suggestion = await call<CommandSuggestion>('suggest_commands', { id });
  return {
    ...suggestion,
    checks: suggestion.checks.map((check) => {
      if (typeof check.fix === 'string' && check.fix.trim() !== '') return check;
      const fix = knownFix(check.command);
      return fix === null ? check : { ...check, fix };
    }),
  };
}

export async function checkDocuments(
  documents: string[],
  exclusions: string[],
): Promise<DocumentsReport> {
  return call<DocumentsReport>('check_documents', { documents, exclusions });
}

export async function updateProject(project: Project): Promise<Project> {
  return call<Project>('update_project', { project });
}

export async function removeProject(id: string): Promise<void> {
  return call<void>('remove_project', { id });
}

export async function projectUsage(id: string): Promise<ProjectUsage> {
  return call<ProjectUsage>('project_usage', { id });
}

export async function startDrift(id: string): Promise<void> {
  return call<void>('start_drift', { id });
}

export async function cancelDrift(id: string): Promise<void> {
  return call<void>('cancel_drift', { id });
}

export async function driftState(id: string): Promise<DriftState> {
  return call<DriftState>('drift_state', { id });
}

export async function listRuns(): Promise<RunList> {
  return call<RunList>('list_runs');
}

export async function getRun(id: string): Promise<RunDetails> {
  return call<RunDetails>('get_run', { id });
}

export async function runEvents(
  id: string,
  after: number,
): Promise<RunEvents> {
  return call<RunEvents>('run_events', { id, after });
}

export async function approvalView(id: string): Promise<ApprovalView> {
  return call<ApprovalView>('approval_view', { id });
}

export async function startRun(
  projectId: string,
  request: string,
  kind: RunKind = 'change',
  depth: Depth = 'quick',
  baseBranch: string | null = null,
  skills: string[] | null = null,
  agents: string[] | null = null,
): Promise<string> {
  return call<string>('start_run', {
    projectId,
    request,
    kind,
    depth,
    baseBranch,
    skills,
    agents,
  });
}

export async function decideScope(
  id: string,
  decision: ScopeInput,
): Promise<void> {
  return call<void>('decide_scope', { id, decision });
}

export async function resumeRun(id: string): Promise<void> {
  return call<void>('resume_run', { id });
}

export async function pauseRun(id: string): Promise<void> {
  return call<void>('pause_run', { id });
}

export async function decideRun(id: string, decision: Decision): Promise<void> {
  return call<void>('decide_run', { id, decision });
}

export async function retryRun(
  id: string,
  models: Models | null,
  agents: AgentOverride[] | null = null,
): Promise<void> {
  return call<void>('retry_run', { id, models, agents });
}

export async function reviseRun(id: string, comment: string): Promise<void> {
  return call<void>('revise_run', { id, comment });
}

export async function dismissFindings(
  id: string,
  target: ReviewStage,
  findings: FindingRef[],
  dismissed: boolean,
): Promise<void> {
  return call<void>('dismiss_findings', { id, target, findings, dismissed });
}

export async function discardRun(id: string): Promise<void> {
  return call<void>('discard_run', { id });
}

export async function pushTargets(id: string): Promise<Remote[]> {
  return call<Remote[]>('push_targets', { id });
}

export async function pushRun(
  id: string,
  remote: string,
  separate = false,
): Promise<void> {
  return call<void>('push_run', { id, remote, separate });
}

export async function pullRequestComments(id: string): Promise<PullComments> {
  return call<PullComments>('pull_request_comments', { id });
}

export async function startCorrection(
  id: string,
  request: string,
): Promise<string> {
  return call<string>('start_correction', { id, request });
}

export async function openPushed(
  id: string,
  target: PushedLinkTarget,
): Promise<void> {
  return call<void>('open_pushed', { id, target });
}

export async function pullRequestDraft(
  id: string,
): Promise<PullRequestDraft> {
  return call<PullRequestDraft>('pull_request_draft', { id });
}

export async function createPullRequest(
  id: string,
  title: string,
  body: string,
  draft: boolean,
): Promise<void> {
  return call<void>('create_pull_request', { id, title, body, draft });
}

export async function refreshPullRequest(id: string): Promise<void> {
  return call<void>('refresh_pull_request', { id });
}

export async function projectSkills(projectId: string): Promise<ProjectSkills> {
  return call<ProjectSkills>('project_skills', { projectId });
}

export async function readSkill(
  projectId: string,
  id: string,
  version: SkillReadVersion,
): Promise<SkillSnapshot> {
  return call<SkillSnapshot>('read_skill', { projectId, id, version });
}

export async function activateSkill(
  projectId: string,
  id: string,
  hash: string,
  roles: Role[],
  includeDocuments: boolean,
): Promise<ProjectSkill[]> {
  return call<ProjectSkill[]>('activate_skill', {
    projectId,
    id,
    hash,
    roles,
    includeDocuments,
  });
}

export async function deactivateSkill(
  projectId: string,
  id: string,
): Promise<ProjectSkill[]> {
  return call<ProjectSkill[]>('deactivate_skill', { projectId, id });
}

export async function saveOwnSkill(
  id: string | null,
  name: string,
  description: string,
  instructions: string,
): Promise<string> {
  return call<string>('save_own_skill', {
    id,
    name,
    description,
    instructions,
  });
}

export async function importSkill(path: string): Promise<string> {
  return call<string>('import_skill', { path });
}

export async function deleteOwnSkill(id: string): Promise<void> {
  return call<void>('delete_own_skill', { id });
}

export async function agentTemplates(
  projectId: string,
): Promise<AgentTemplate[]> {
  return call<AgentTemplate[]>('agent_templates', { projectId });
}

export async function saveAgent(
  projectId: string,
  agent: AgentInput,
): Promise<ProjectAgent[]> {
  return call<ProjectAgent[]>('save_agent', { projectId, agent });
}

export async function deleteAgent(
  projectId: string,
  id: string,
): Promise<ProjectAgent[]> {
  return call<ProjectAgent[]>('delete_agent', { projectId, id });
}

export async function workItemsStatus(
  projectId: string,
  provider: WorkItemProvider,
): Promise<WorkItemsStatus> {
  return call<WorkItemsStatus>('work_items_status', { projectId, provider });
}

export async function connectWorkItems(
  projectId: string,
  provider: WorkItemProvider,
  input: { url: string; email: string | null; token: string | null },
): Promise<WorkItemsStatus> {
  return call<WorkItemsStatus>('connect_work_items', {
    projectId,
    provider,
    input,
  });
}

export async function disconnectWorkItems(
  projectId: string,
  provider: WorkItemProvider,
): Promise<WorkItemsStatus> {
  return call<WorkItemsStatus>('disconnect_work_items', {
    projectId,
    provider,
  });
}

export async function searchWorkItems(
  projectId: string,
  provider: WorkItemProvider,
  query: string,
  includeClosed: boolean,
): Promise<WorkItemSummary[]> {
  return call<WorkItemSummary[]>('search_work_items', {
    projectId,
    provider,
    query,
    includeClosed,
  });
}

export async function getWorkItem(
  projectId: string,
  provider: WorkItemProvider,
  workItemId: number,
): Promise<ImportedWorkItem> {
  return call<ImportedWorkItem>('get_work_item', {
    projectId,
    provider,
    workItemId,
  });
}
