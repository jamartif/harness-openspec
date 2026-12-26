import type { Depth } from './api';

const STORAGE_KEY = 'harness-openspec:drafts';

type DraftStore = {
  projects: Record<string, Record<string, string>>;
  runs: Record<string, Record<string, string>>;
};

function emptyStore(): DraftStore {
  return { projects: {}, runs: {} };
}

function getStorage(): Storage | null {
  try {
    if (typeof globalThis === 'undefined' || !('localStorage' in globalThis)) {
      return null;
    }
    return globalThis.localStorage;
  } catch {
    return null;
  }
}

function sanitizeBucket(value: unknown): Record<string, Record<string, string>> {
  const result: Record<string, Record<string, string>> = {};
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return result;
  }
  for (const [id, fields] of Object.entries(value)) {
    if (
      typeof fields !== 'object' ||
      fields === null ||
      Array.isArray(fields)
    ) {
      continue;
    }
    const cleanFields: Record<string, string> = {};
    for (const [field, text] of Object.entries(fields)) {
      if (typeof text === 'string') {
        cleanFields[field] = text;
      }
    }
    if (Object.keys(cleanFields).length > 0) {
      result[id] = cleanFields;
    }
  }
  return result;
}

function readStore(): DraftStore {
  const storage = getStorage();
  if (!storage) return emptyStore();
  try {
    const raw = storage.getItem(STORAGE_KEY);
    if (!raw) return emptyStore();
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return emptyStore();
    }
    const record = parsed as Record<string, unknown>;
    return {
      projects: sanitizeBucket(record.projects),
      runs: sanitizeBucket(record.runs),
    };
  } catch {
    return emptyStore();
  }
}

function writeStore(store: DraftStore): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(store));
  } catch {
    // Sin almacenamiento disponible o lleno: el borrador sigue en memoria.
  }
}

function getDraft(scope: 'projects' | 'runs', id: string, field: string): string {
  const store = readStore();
  return store[scope][id]?.[field] ?? '';
}

function setDraft(
  scope: 'projects' | 'runs',
  id: string,
  field: string,
  value: string,
): void {
  const store = readStore();
  if (value === '') {
    const fields = store[scope][id];
    if (fields) {
      delete fields[field];
      if (Object.keys(fields).length === 0) {
        delete store[scope][id];
      }
    }
  } else {
    const fields = store[scope][id] ?? {};
    fields[field] = value;
    store[scope][id] = fields;
  }
  writeStore(store);
}

function clearDraft(scope: 'projects' | 'runs', id: string, field: string): void {
  const store = readStore();
  const fields = store[scope][id];
  if (!fields) return;
  delete fields[field];
  if (Object.keys(fields).length === 0) {
    delete store[scope][id];
  }
  writeStore(store);
}

function clearScope(scope: 'projects' | 'runs', id: string): void {
  const store = readStore();
  if (!(id in store[scope])) return;
  delete store[scope][id];
  writeStore(store);
}

export function getProjectDraft(projectId: string, field: string): string {
  return getDraft('projects', projectId, field);
}

export function setProjectDraft(
  projectId: string,
  field: string,
  value: string,
): void {
  setDraft('projects', projectId, field, value);
}

export function clearProjectDraft(projectId: string, field: string): void {
  clearDraft('projects', projectId, field);
}

export function clearProjectDrafts(projectId: string): void {
  clearScope('projects', projectId);
}

export function getRunDraft(runId: string, field: string): string {
  return getDraft('runs', runId, field);
}

export function setRunDraft(runId: string, field: string, value: string): void {
  setDraft('runs', runId, field, value);
}

export function clearRunDraft(runId: string, field: string): void {
  clearDraft('runs', runId, field);
}

export function clearRunDrafts(runId: string): void {
  clearScope('runs', runId);
}

export function getRequestDraft(projectId: string): string {
  return getProjectDraft(projectId, 'request');
}

export function setRequestDraft(projectId: string, value: string): void {
  setProjectDraft(projectId, 'request', value);
}

export function clearRequestDraft(projectId: string): void {
  clearProjectDraft(projectId, 'request');
}

export type RequestKind = 'change' | 'bug';

export function getRequestKindDraft(projectId: string): RequestKind {
  return getProjectDraft(projectId, 'requestKind') === 'bug' ? 'bug' : 'change';
}

export function setRequestKindDraft(
  projectId: string,
  kind: RequestKind,
): void {
  setProjectDraft(projectId, 'requestKind', kind);
}

export function clearRequestKindDraft(projectId: string): void {
  clearProjectDraft(projectId, 'requestKind');
}

export function getRequestDepthDraft(projectId: string): Depth {
  return getProjectDraft(projectId, 'requestDepth') === 'full'
    ? 'full'
    : 'quick';
}

export function hasRequestDepthDraft(projectId: string): boolean {
  return getProjectDraft(projectId, 'requestDepth') !== '';
}

export function setRequestDepthDraft(projectId: string, depth: Depth): void {
  setProjectDraft(projectId, 'requestDepth', depth);
}

export function clearRequestDepthDraft(projectId: string): void {
  clearProjectDraft(projectId, 'requestDepth');
}

export function getRequestBranchDraft(projectId: string): string {
  return getProjectDraft(projectId, 'requestBranch');
}

export function setRequestBranchDraft(projectId: string, branch: string): void {
  setProjectDraft(projectId, 'requestBranch', branch);
}

export function clearRequestBranchDraft(projectId: string): void {
  clearProjectDraft(projectId, 'requestBranch');
}
