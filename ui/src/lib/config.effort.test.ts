import { beforeEach, describe, expect, it } from 'vitest';
import {
  CONFIG_DRAFT_FIELD,
  formFromProject,
  formSignature,
  hasDirtyConfigDraft,
  parseForm,
  projectSignature,
  readConfigDraft,
} from './config';
import { setProjectDraft } from './drafts';
import { makeProject } from '../test/fixtures';

function draft(overrides: Record<string, unknown> = {}) {
  return {
    name: 'Proyecto',
    baseBranch: 'main',
    setup: [],
    checks: [],
    timeoutMinutes: '30',
    documents: [],
    documentExclusions: [],
    models: {
      drafter: { cli: 'claude', model: 'claude-opus-5-6', effort: 'high' },
      reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
      implementer: { cli: 'claude', model: 'claude-opus-5-6' },
      escalation: null,
    },
    ...overrides,
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe('configuración con esfuerzo', () => {
  it('lee el esfuerzo de texto de un borrador y quita los que no son texto', () => {
    const form = parseForm(draft());
    expect(form?.models.drafter).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    });

    const nonText = parseForm(
      draft({
        models: {
          drafter: { cli: 'claude', model: 'claude-opus-5-6', effort: 7 },
          reviewer: { cli: 'claude', model: 'claude-opus-5-6', effort: null },
          implementer: {
            cli: 'claude',
            model: 'claude-opus-5-6',
            effort: '',
          },
          escalation: null,
        },
      }),
    );
    expect(nonText?.models.drafter).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
    });
    expect(nonText?.models.reviewer).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
    });
    expect(nonText?.models.implementer).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
    });
  });

  it('el esfuerzo forma parte de la firma y de los cambios sin guardar', () => {
    const project = makeProject({ id: 'p1' });
    const withHigh = formFromProject(project);
    withHigh.models.drafter = { ...withHigh.models.drafter, effort: 'high' };
    expect(formSignature(withHigh)).not.toBe(projectSignature(project));

    const sameHigh = makeProject({
      id: 'p1',
      models: {
        ...project.models,
        drafter: { ...project.models.drafter, effort: 'high' },
      },
    });
    expect(formSignature(withHigh)).toBe(projectSignature(sameHigh));

    setProjectDraft(
      project.id,
      CONFIG_DRAFT_FIELD,
      JSON.stringify(withHigh),
    );
    expect(hasDirtyConfigDraft(project)).toBe(true);
    expect(readConfigDraft(project.id)?.models.drafter.effort).toBe('high');
    expect(hasDirtyConfigDraft(sameHigh)).toBe(false);
  });

  it('sin definir y null firman igual', () => {
    const project = makeProject({ id: 'p1' });
    const form = formFromProject(project);
    const withNull = makeProject({
      id: 'p1',
      models: {
        ...project.models,
        drafter: { ...project.models.drafter, effort: null },
      },
    });
    expect(formSignature(form)).toBe(projectSignature(withNull));
  });
});
