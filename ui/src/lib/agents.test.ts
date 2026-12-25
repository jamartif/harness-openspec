import { describe, expect, it } from 'vitest';
import type {
  ActiveSkill,
  AgentTemplate,
  ProjectAgent,
  RunAgent,
} from './api';
import {
  agentModelText,
  agentName,
  agentTaskText,
  agentTemplateWarnings,
  defaultAgentSkillIds,
  groupAgentTemplates,
  parseAgentPaths,
  projectAgentSkillsText,
} from './agents';

function activeSkill(overrides: Partial<ActiveSkill> = {}): ActiveSkill {
  return {
    id: 'claude:diseno',
    name: 'Diseño',
    description: 'Guía',
    origin: { kind: 'claude', label: 'Claude' },
    hash: 'h1',
    roles: ['implementer'],
    includeDocuments: false,
    instructionsChars: 100,
    documentsChars: 0,
    ...overrides,
  };
}

function template(overrides: Partial<AgentTemplate> = {}): AgentTemplate {
  return {
    id: 'claude:seguridad',
    name: 'Seguridad',
    description: 'Revisa inyecciones',
    origin: { kind: 'claude', label: 'Claude' },
    location: '/home/u/.claude/agents/seguridad.md',
    instructions: 'Busca fallos.',
    warnings: [],
    problem: null,
    ...overrides,
  };
}

function projectAgent(overrides: Partial<ProjectAgent> = {}): ProjectAgent {
  return {
    id: 'g1',
    name: 'UI',
    instructions: 'Haz interfaz.',
    kind: 'implementer',
    paths: [],
    stages: [],
    choice: null,
    skills: [],
    ...overrides,
  };
}

describe('agents: ayudantes', () => {
  it('describe qué hace cada agente y qué modelo usa', () => {
    expect(
      agentTaskText(
        projectAgent({ kind: 'implementer', paths: ['ui/', '*.svelte'] }),
      ),
    ).toBe('Implementa las tareas que toquen ui/, *.svelte');
    expect(agentTaskText(projectAgent({ kind: 'implementer', paths: [] }))).toBe(
      'Implementa todas las tareas',
    );
    expect(
      agentTaskText(projectAgent({ kind: 'reviewer', stages: ['spec', 'diff'] })),
    ).toBe('Revisa la propuesta y el resultado');
    expect(
      agentTaskText(projectAgent({ kind: 'reviewer', stages: ['spec'] })),
    ).toBe('Revisa la propuesta');
    expect(
      agentTaskText(projectAgent({ kind: 'reviewer', stages: ['diff'] })),
    ).toBe('Revisa el resultado');

    expect(agentModelText(projectAgent({ kind: 'implementer' }))).toBe(
      'El modelo de implementar',
    );
    expect(agentModelText(projectAgent({ kind: 'reviewer' }))).toBe(
      'El modelo de revisar',
    );
    expect(
      agentModelText(
        projectAgent({
          kind: 'reviewer',
          choice: {
            cli: 'claude',
            model: 'claude-sonnet-5-6',
            effort: 'high',
          },
        }),
      ),
    ).toBe('Claude · claude-sonnet-5-6 · esfuerzo high');
    expect(
      agentModelText(
        projectAgent({
          kind: 'reviewer',
          choice: { cli: 'codex', model: 'gpt-5.2-codex', effort: '' },
        }),
      ),
    ).toBe('Codex · gpt-5.2-codex');
  });

  it('resuelve el nombre del agente y muestra Agente retirado si falta', () => {
    const agents: RunAgent[] = [
      {
        id: 'g1',
        name: 'Seguridad',
        kind: 'reviewer',
        paths: [],
        stages: ['diff'],
        choice: null,
        skills: [],
        hash: 'h1',
      },
    ];
    expect(agentName(agents, 'g1')).toBe('Seguridad');
    expect(agentName(agents, 'g2')).toBe('Agente retirado');
    expect(agentName(undefined, 'g1')).toBe('Agente retirado');
    expect(agentName(agents, null)).toBe('');
  });

  it('redacta los avisos de una definición y el origen del repositorio', () => {
    expect(
      agentTemplateWarnings(
        template({
          warnings: ['commands', 'tools'],
          origin: { kind: 'repository', label: 'Repositorio' },
        }),
      ),
    ).toEqual([
      'Pide ejecutar comandos. No tendrá terminal: esa parte no funcionará.',
      'Declara herramientas propias. No se le darán.',
      'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de guardarla.',
    ]);
    expect(agentTemplateWarnings(template())).toEqual([]);
  });

  it('agrupa definiciones por origen y busca por nombre, descripción u origen', () => {
    const own = template({
      id: 'project:p0:g1',
      name: 'Del otro',
      origin: { kind: 'own', label: 'Proyecto Otro' },
      location: '',
    });
    const repo = template({
      id: 'repo:seguridad',
      name: 'Seguridad',
      origin: { kind: 'repository', label: 'Repositorio' },
    });
    const claude = template();
    const groups = groupAgentTemplates([claude, repo, own], '');
    expect(groups.map((group) => group.label)).toEqual([
      'Proyecto Otro',
      'Repositorio',
      'Claude',
    ]);
    expect(
      groupAgentTemplates([claude, repo, own], 'claude').map(
        (group) => group.label,
      ),
    ).toEqual(['Claude']);
  });

  it('normaliza rutas y elige las skills de la función', () => {
    expect(parseAgentPaths(' ui/ \n\n*.svelte\nui/\r\n')).toEqual([
      'ui/',
      '*.svelte',
    ]);
    const skills = [
      activeSkill({ id: 'a', name: 'A', roles: ['implementer'] }),
      activeSkill({ id: 'b', name: 'B', roles: ['reviewer'] }),
      activeSkill({ id: 'c', name: 'C', roles: [] }),
      activeSkill({ id: 'd', name: 'D', roles: ['implementer', 'reviewer'] }),
    ];
    expect(defaultAgentSkillIds(skills, 'reviewer')).toEqual(['b', 'd']);
    expect(defaultAgentSkillIds(skills, 'implementer')).toEqual(['a', 'd']);
    expect(
      projectAgentSkillsText(projectAgent({ skills: ['a', 'c'] }), skills),
    ).toBe('Skills: A, C');
    expect(projectAgentSkillsText(projectAgent({ skills: [] }), skills)).toBe(
      'Sin skills',
    );
  });
});
