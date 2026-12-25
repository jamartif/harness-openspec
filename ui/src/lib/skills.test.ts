import { describe, expect, it } from 'vitest';
import {
  activeDocumentsLabel,
  activeSkillTokens,
  groupSkills,
  matchesSkill,
  problemText,
  rolesText,
  skillTokens,
  skillWarnings,
} from './skills';
import type { ActiveSkill, SkillInfo } from './api';

function info(overrides: Partial<SkillInfo> = {}): SkillInfo {
  return {
    id: 'claude:diseno',
    name: 'Diseño',
    description: 'Guía de interfaz',
    origin: { kind: 'claude', label: 'Claude' },
    location: '/home/u/.claude/skills/diseno',
    hash: 'h1',
    instructionsChars: 400,
    documentsChars: 0,
    documents: [],
    documentsTooLarge: false,
    omitted: [],
    omittedCount: 0,
    warnings: [],
    problem: null,
    ...overrides,
  };
}

function active(
  overrides: Partial<ActiveSkill> = {},
): ActiveSkill {
  return {
    id: 'claude:diseno',
    name: 'Diseño',
    description: 'Guía de interfaz',
    origin: { kind: 'claude', label: 'Claude' },
    hash: 'h1',
    roles: ['implementer'],
    includeDocuments: false,
    instructionsChars: 400,
    documentsChars: 0,
    ...overrides,
  };
}

describe('skills: ayudantes', () => {
  it('busca por nombre, descripción y origen sin distinguir mayúsculas ni acentos', () => {
    const skill = info({
      name: 'Diseño de interfaz',
      description: 'Revisa la accesibilidad',
      origin: { kind: 'plugin', label: 'Plugin Útil' },
    });
    expect(matchesSkill(skill, 'diseno')).toBe(true);
    expect(matchesSkill(skill, 'ACCESIBILIDAD')).toBe(true);
    expect(matchesSkill(skill, 'util')).toBe(true);
    expect(matchesSkill(skill, '  ')).toBe(true);
    expect(matchesSkill(skill, 'pagos')).toBe(false);
  });

  it('agrupa por origen con las propias y las del repositorio primero', () => {
    const own = info({
      id: 'own:mia',
      name: 'Mía',
      origin: { kind: 'own', label: 'Tuya' },
    });
    const repo = info({
      id: 'repo:reglas',
      name: 'Reglas',
      origin: { kind: 'repository', label: 'Repositorio' },
    });
    const codex = info({
      id: 'codex:b',
      name: 'Beta',
      origin: { kind: 'codex', label: 'Codex' },
    });
    const claude = info({
      id: 'claude:a',
      name: 'Alfa',
      origin: { kind: 'claude', label: 'Claude' },
    });

    const groups = groupSkills([claude, codex, repo, own], '');
    expect(groups.map((group) => group.label)).toEqual([
      'Tuya',
      'Repositorio',
      'Claude',
      'Codex',
    ]);
    expect(groups[0].skills.map((skill) => skill.id)).toEqual(['own:mia']);

    const onlyCodex = groupSkills([claude, codex, repo, own], 'beta');
    expect(onlyCodex.map((group) => group.label)).toEqual(['Codex']);
  });

  it('estima tokens por llamada entre 4, redondeando a la centena con mínimo 100', () => {
    expect(skillTokens(0)).toBe(100);
    expect(skillTokens(100)).toBe(100);
    expect(skillTokens(400)).toBe(100);
    expect(skillTokens(600)).toBe(200);
    expect(skillTokens(4000)).toBe(1000);
    expect(activeSkillTokens(active({ instructionsChars: 800, documentsChars: 800 }))).toBe(200);
    expect(
      activeSkillTokens(
        active({
          instructionsChars: 800,
          documentsChars: 800,
          includeDocuments: true,
        }),
      ),
    ).toBe(400);
  });

  it('redacta avisos, problemas y etiquetas con los textos del diseño', () => {
    const skill = info({
      warnings: ['commands', 'tools', 'files'],
      omittedCount: 3,
      origin: { kind: 'repository', label: 'Repositorio' },
      documents: ['a.md', 'b.md'],
    });
    expect(skillWarnings(skill)).toEqual([
      'Pide ejecutar comandos. Los agentes no tienen terminal: esa parte no funcionará.',
      'Pide herramientas propias. No se le darán.',
      '3 archivos no se entregan (scripts, imágenes u otros).',
      'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de activarla.',
    ]);
    expect(problemText('unreadable')).toBe('No se puede leer.');
    expect(problemText('tooLarge')).toBe(
      'El archivo SKILL.md supera el tamaño permitido.',
    );
    expect(problemText('empty')).toBe('No tiene instrucciones.');
    expect(rolesText(['reviewer', 'drafter'])).toBe('redactar y revisar');
    expect(rolesText([])).toBe('solo para agentes');
    expect(activeDocumentsLabel({ documentsChars: 10 }, skill)).toBe(
      'Incluir sus 2 documentos',
    );
  });
});
