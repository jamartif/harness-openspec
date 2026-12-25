import { CLI_NAMES } from './api';
import type { Check, ExecCli, ModelChoice, Models, Project } from './api';
import { clearProjectDraft, getProjectDraft } from './drafts';
import { normalizeEffort } from './effort';

export const CONFIG_DRAFT_FIELD = 'config';

export type ConfigFormState = {
  name: string;
  baseBranch: string;
  setup: string[];
  checks: Check[];
  timeoutMinutes: string;
  documents: string[];
  documentExclusions: string[];
  models: Models;
  tokenLimitEnabled: boolean;
  /** Lo escrito; se conserva aunque se desmarque la casilla. */
  tokenLimit: string;
};

export const DEFAULT_TOKEN_LIMIT = '2000000';

/** El entero escrito, o 0 para que la app responda con el rango admitido. */
export function tokenLimitValue(text: string): number {
  const value = Number(text);
  if (text.trim() === '' || !Number.isSafeInteger(value) || value < 0) return 0;
  return value;
}

export function formTokenLimit(form: ConfigFormState): number | null {
  return form.tokenLimitEnabled ? tokenLimitValue(form.tokenLimit) : null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function copyChoice(choice: ModelChoice): ModelChoice {
  const effort = normalizeEffort(choice.effort);
  return effort === null
    ? { cli: choice.cli, model: choice.model }
    : { cli: choice.cli, model: choice.model, effort };
}

export function cloneModels(models: Models): Models {
  return {
    drafter: copyChoice(models.drafter),
    reviewer: copyChoice(models.reviewer),
    implementer: copyChoice(models.implementer),
    escalation: models.escalation ? copyChoice(models.escalation) : null,
  };
}

export function cloneChecks(checks: Check[]): Check[] {
  return checks.map((check) => {
    const copy: Check = {
      name: check.name,
      command: check.command,
    };
    if (typeof check.fix === 'string' && check.fix.trim() !== '') {
      copy.fix = check.fix;
    }
    return copy;
  });
}

function fixSignature(check: Check): string | null {
  return typeof check.fix === 'string' && check.fix.trim() !== ''
    ? check.fix
    : null;
}

export function minutesFromSeconds(seconds: number): string {
  const minutes = seconds / 60;
  if (Number.isInteger(minutes)) return String(minutes);
  return String(Number(minutes.toFixed(6)));
}

export function secondsFromMinutes(minutes: string): number {
  const value = Number(minutes);
  if (!Number.isFinite(value)) return 0;
  return Math.round(value * 60);
}

export function formFromProject(source: Project): ConfigFormState {
  return {
    name: source.name,
    baseBranch: source.config.baseBranch,
    setup: [...source.config.setup],
    checks: cloneChecks(source.config.checks),
    timeoutMinutes: minutesFromSeconds(source.config.checkTimeoutSecs),
    documents: Array.isArray(source.config.documents)
      ? [...source.config.documents]
      : [],
    documentExclusions: Array.isArray(source.config.documentExclusions)
      ? [...source.config.documentExclusions]
      : [],
    models: cloneModels(source.models),
    tokenLimitEnabled: typeof source.config.tokenLimit === 'number',
    tokenLimit:
      typeof source.config.tokenLimit === 'number'
        ? String(source.config.tokenLimit)
        : DEFAULT_TOKEN_LIMIT,
  };
}

function isExecCli(value: unknown): value is ExecCli {
  return (
    typeof value === 'string' &&
    Object.prototype.hasOwnProperty.call(CLI_NAMES, value)
  );
}

function parseChoice(value: unknown): ModelChoice | null {
  if (!isRecord(value)) return null;
  if (!isExecCli(value.cli)) return null;
  if (typeof value.model !== 'string') return null;
  const effort = normalizeEffort(value.effort);
  return effort === null
    ? { cli: value.cli, model: value.model }
    : { cli: value.cli, model: value.model, effort };
}

function parseStringList(value: unknown): string[] | null {
  if (value === undefined || value === null) return [];
  if (!Array.isArray(value) || !value.every((item) => typeof item === 'string')) {
    return null;
  }
  return [...value];
}

export function parseForm(value: unknown): ConfigFormState | null {
  if (!isRecord(value)) return null;
  if (typeof value.name !== 'string') return null;
  if (typeof value.baseBranch !== 'string') return null;
  if (typeof value.timeoutMinutes !== 'string') return null;
  if (
    !Array.isArray(value.setup) ||
    !value.setup.every((item) => typeof item === 'string')
  ) {
    return null;
  }
  if (
    !Array.isArray(value.checks) ||
    !value.checks.every(
      (item) =>
        isRecord(item) &&
        typeof item.name === 'string' &&
        typeof item.command === 'string',
    )
  ) {
    return null;
  }
  const documents = parseStringList(value.documents);
  if (!documents) return null;
  const documentExclusions = parseStringList(value.documentExclusions);
  if (!documentExclusions) return null;
  if (!isRecord(value.models)) return null;
  const drafter = parseChoice(value.models.drafter);
  const reviewer = parseChoice(value.models.reviewer);
  const implementer = parseChoice(value.models.implementer);
  if (!drafter || !reviewer || !implementer) return null;
  let escalation: ModelChoice | null = null;
  if (value.models.escalation !== undefined && value.models.escalation !== null) {
    escalation = parseChoice(value.models.escalation);
    if (!escalation) return null;
  }
  return {
    name: value.name,
    baseBranch: value.baseBranch,
    setup: [...value.setup],
    checks: value.checks.map((item) => {
      const check = item as { name: string; command: string; fix?: unknown };
      const copy: Check = { name: check.name, command: check.command };
      if (typeof check.fix === 'string') copy.fix = check.fix;
      return copy;
    }),
    timeoutMinutes: value.timeoutMinutes,
    documents,
    documentExclusions,
    models: { drafter, reviewer, implementer, escalation },
    tokenLimitEnabled: value.tokenLimitEnabled === true,
    tokenLimit:
      typeof value.tokenLimit === 'string'
        ? value.tokenLimit
        : DEFAULT_TOKEN_LIMIT,
  };
}

export function readConfigDraft(projectId: string): ConfigFormState | null {
  const raw = getProjectDraft(projectId, CONFIG_DRAFT_FIELD);
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    const form = parseForm(parsed);
    if (!form) {
      clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
      return null;
    }
    return form;
  } catch {
    clearProjectDraft(projectId, CONFIG_DRAFT_FIELD);
    return null;
  }
}

function choiceSignature(
  choice: ModelChoice | null | undefined,
): { cli: ExecCli; model: string; effort: string | null } | null {
  return choice
    ? {
        cli: choice.cli,
        model: choice.model,
        effort: normalizeEffort(choice.effort),
      }
    : null;
}

export function formSignature(form: ConfigFormState): string {
  return JSON.stringify({
    name: form.name,
    baseBranch: form.baseBranch,
    setup: form.setup,
    checks: form.checks.map((check) => ({
      name: check.name,
      command: check.command,
      fix: fixSignature(check),
    })),
    checkTimeoutSecs: secondsFromMinutes(form.timeoutMinutes),
    documents: form.documents,
    documentExclusions: form.documentExclusions,
    models: {
      drafter: choiceSignature(form.models.drafter),
      reviewer: choiceSignature(form.models.reviewer),
      implementer: choiceSignature(form.models.implementer),
      escalation: choiceSignature(form.models.escalation),
    },
    tokenLimit: formTokenLimit(form),
  });
}

export function projectSignature(source: Project): string {
  return JSON.stringify({
    name: source.name,
    baseBranch: source.config.baseBranch,
    setup: source.config.setup,
    checks: source.config.checks.map((check) => ({
      name: check.name,
      command: check.command,
      fix: fixSignature(check),
    })),
    checkTimeoutSecs: source.config.checkTimeoutSecs,
    documents: Array.isArray(source.config.documents)
      ? source.config.documents
      : [],
    documentExclusions: Array.isArray(source.config.documentExclusions)
      ? source.config.documentExclusions
      : [],
    models: {
      drafter: choiceSignature(source.models.drafter),
      reviewer: choiceSignature(source.models.reviewer),
      implementer: choiceSignature(source.models.implementer),
      escalation: choiceSignature(source.models.escalation),
    },
    tokenLimit: source.config.tokenLimit ?? null,
  });
}

export function hasDirtyConfigDraft(project: Project): boolean {
  const draft = readConfigDraft(project.id);
  if (!draft) return false;
  return formSignature(draft) !== projectSignature(project);
}
