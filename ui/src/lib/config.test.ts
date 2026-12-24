import { beforeEach, describe, expect, it } from 'vitest';
import { CONFIG_DRAFT_FIELD, formFromProject, parseForm, readConfigDraft } from './config';
import { getProjectDraft, setProjectDraft } from './drafts';
import { makeProject } from '../test/fixtures';
import type { Models } from './api';

beforeEach(() => {
  localStorage.clear();
});

const allModels: Models = {
  drafter: { cli: 'codex', model: 'gpt-5.2-codex' },
  reviewer: { cli: 'copilot', model: 'auto' },
  implementer: { cli: 'opencode', model: 'opencode-go/glm-5' },
};

describe('configuración de modelos', () => {
  it('acepta las cuatro CLI al leer un borrador guardado', () => {
    expect(
      parseForm({
        name: 'Proyecto',
        baseBranch: 'main',
        setup: [],
        checks: [],
        timeoutMinutes: '30',
        models: allModels,
      }),
    ).toEqual({
      name: 'Proyecto',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      models: allModels,
    });
  });

  it('recupera un borrador guardado con Codex y Copilot', () => {
    const project = makeProject({ id: 'p1' });
    const form = formFromProject(project);
    form.models = allModels;
    setProjectDraft(
      project.id,
      CONFIG_DRAFT_FIELD,
      JSON.stringify(form),
    );

    expect(readConfigDraft(project.id)?.models).toEqual(allModels);
  });

  it('descarta un borrador con una CLI desconocida', () => {
    const project = makeProject({ id: 'p1' });
    const form = formFromProject(project);
    setProjectDraft(
      project.id,
      CONFIG_DRAFT_FIELD,
      JSON.stringify({
        ...form,
        models: {
          ...form.models,
          drafter: { cli: 'otra', model: 'modelo-x' },
        },
      }),
    );

    expect(readConfigDraft(project.id)).toBeNull();
    expect(getProjectDraft(project.id, CONFIG_DRAFT_FIELD)).toBe('');
  });
});
