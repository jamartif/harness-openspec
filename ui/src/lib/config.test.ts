import { beforeEach, describe, expect, it } from 'vitest';
import {
  CONFIG_DRAFT_FIELD,
  cloneChecks,
  formFromProject,
  formSignature,
  parseForm,
  projectSignature,
  readConfigDraft,
  tokenLimitValue,
} from './config';
import { getProjectDraft, setProjectDraft } from './drafts';
import { makeConfig, makeProject } from '../test/fixtures';
import type { Models } from './api';

beforeEach(() => {
  localStorage.clear();
});

const allModels: Models = {
  drafter: { cli: 'codex', model: 'gpt-5.2-codex' },
  reviewer: { cli: 'copilot', model: 'auto' },
  implementer: { cli: 'opencode', model: 'opencode-go/glm-5' },
  escalation: null,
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
        documents: [],
        documentExclusions: [],
        models: allModels,
      }),
    ).toEqual({
      name: 'Proyecto',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      documents: [],
      documentExclusions: [],
      models: allModels,
      tokenLimitEnabled: false,
      tokenLimit: '2000000',
    });
  });

  it('lee un borrador antiguo sin los campos de documentos como listas vacías', () => {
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
      documents: [],
      documentExclusions: [],
      models: allModels,
      tokenLimitEnabled: false,
      tokenLimit: '2000000',
    });
  });

  it('descarta un borrador con documentos o exclusiones que no son listas de texto', () => {
    const base = {
      name: 'Proyecto',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      models: allModels,
    };
    expect(parseForm({ ...base, documents: [3] })).toBeNull();
    expect(parseForm({ ...base, documentExclusions: 'privado' })).toBeNull();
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

describe('orden de arreglo en comprobaciones', () => {
  it('conserva el arreglo al copiar y omite los que están en blanco', () => {
    expect(
      cloneChecks([
        { name: 'formato', command: 'cargo fmt --all --check', fix: 'cargo fmt --all' },
        { name: 'tests', command: 'cargo test', fix: '   ' },
        { name: 'lint', command: 'npm run lint' },
      ]),
    ).toEqual([
      {
        name: 'formato',
        command: 'cargo fmt --all --check',
        fix: 'cargo fmt --all',
      },
      { name: 'tests', command: 'cargo test' },
      { name: 'lint', command: 'npm run lint' },
    ]);
  });

  it('lee el arreglo de un borrador y mantiene los borradores antiguos', () => {
    const form = formFromProject(
      makeProject({
        config: makeConfig({
          checks: [
            {
              name: 'formato',
              command: 'cargo fmt --all --check',
              fix: 'cargo fmt --all',
            },
          ],
        }),
      }),
    );
    setProjectDraft('p1', CONFIG_DRAFT_FIELD, JSON.stringify(form));

    expect(readConfigDraft('p1')?.checks).toEqual([
      {
        name: 'formato',
        command: 'cargo fmt --all --check',
        fix: 'cargo fmt --all',
      },
    ]);
    expect(
      parseForm({
        name: 'Proyecto',
        baseBranch: 'main',
        setup: [],
        checks: [{ name: 'tests', command: 'npm test' }],
        timeoutMinutes: '30',
        models: allModels,
      })?.checks,
    ).toEqual([{ name: 'tests', command: 'npm test' }]);
  });

  it('el arreglo cuenta como cambio sin guardar y un vacío equivale a ausente', () => {
    const project = makeProject({
      config: makeConfig({
        checks: [{ name: 'formato', command: 'cargo fmt --all --check' }],
      }),
    });
    const form = formFromProject(project);
    expect(formSignature(form)).toBe(projectSignature(project));

    form.checks[0].fix = 'cargo fmt --all';
    expect(formSignature(form)).not.toBe(projectSignature(project));

    const saved = makeProject({
      config: makeConfig({
        checks: [
          {
            name: 'formato',
            command: 'cargo fmt --all --check',
            fix: 'cargo fmt --all',
          },
        ],
      }),
    });
    expect(formSignature(form)).toBe(projectSignature(saved));

    form.checks[0].fix = '   ';
    expect(formSignature(form)).toBe(projectSignature(project));
  });
});

describe('refuerzo y límite en el borrador', () => {
  it('lee como desactivados los que faltan en un borrador antiguo', () => {
    const { escalation: _, ...models } = allModels;
    const form = parseForm({
      name: 'Proyecto',
      baseBranch: 'main',
      setup: [],
      checks: [],
      timeoutMinutes: '30',
      models,
    });

    expect(form?.models.escalation).toBeNull();
    expect(form?.tokenLimitEnabled).toBe(false);
  });

  it.each([
    ['', 0],
    ['-1', 0],
    ['1.5', 0],
    ['abc', 0],
    ['50000', 50000],
  ])('convierte el límite «%s» en %i', (text, value) => {
    expect(tokenLimitValue(text)).toBe(value);
  });
});
