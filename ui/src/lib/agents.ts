import {
  CLI_NAMES,
  type ActiveSkill,
  type AgentKind,
  type AgentTemplate,
  type ModelChoice,
  type ProjectAgent,
  type ReviewStage,
  type RunAgent,
  type SkillOriginKind,
  type SkillProblem,
} from './api';
import { normalizeEffort } from './effort';
import { normalizeSearch } from './skills';

export type AgentFormPrefill = {
  name: string;
  instructions: string;
  warnings: string[];
};

export function agentReviewStagesText(stages: ReviewStage[]): string {
  const spec = stages.includes('spec');
  const diff = stages.includes('diff');
  if (spec && diff) return 'Revisa la propuesta y el resultado';
  if (spec) return 'Revisa la propuesta';
  if (diff) return 'Revisa el resultado';
  return 'Revisa';
}

export function agentTaskText(
  agent: Pick<ProjectAgent, 'kind' | 'paths' | 'stages'>,
): string {
  if (agent.kind === 'reviewer') {
    return agentReviewStagesText(agent.stages ?? []);
  }
  const paths = (agent.paths ?? [])
    .map((path) => path.trim())
    .filter((path) => path !== '');
  if (paths.length === 0) return 'Implementa todas las tareas';
  return `Implementa las tareas que toquen ${paths.join(', ')}`;
}

export function agentModelText(
  agent: Pick<ProjectAgent, 'kind' | 'choice'>,
): string {
  const choice = agent.choice;
  if (!choice) {
    return agent.kind === 'implementer'
      ? 'El modelo de implementar'
      : 'El modelo de revisar';
  }
  const cli = CLI_NAMES[choice.cli] ?? choice.cli;
  const effort = normalizeEffort(choice.effort);
  const suffix = effort === null ? '' : ` · esfuerzo ${effort}`;
  return `${cli} · ${choice.model}${suffix}`;
}

export const RETIRED_AGENT_NAME = 'Agente retirado';

export function agentName(
  agents: RunAgent[] | null | undefined,
  id: string | null | undefined,
): string {
  if (!id) return '';
  return (
    (agents ?? []).find((agent) => agent.id === id)?.name ?? RETIRED_AGENT_NAME
  );
}

export function agentTemplateProblemText(problem: SkillProblem): string {
  switch (problem) {
    case 'unreadable':
      return 'No se puede leer.';
    case 'tooLarge':
      return 'El archivo supera el tamaño permitido.';
    case 'empty':
      return 'No tiene instrucciones.';
  }
}

export function agentTemplateWarnings(template: AgentTemplate): string[] {
  const texts: string[] = [];
  if (template.warnings.includes('commands')) {
    texts.push(
      'Pide ejecutar comandos. No tendrá terminal: esa parte no funcionará.',
    );
  }
  if (template.warnings.includes('tools')) {
    texts.push('Declara herramientas propias. No se le darán.');
  }
  if (template.origin.kind === 'repository') {
    texts.push(
      'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de guardarla.',
    );
  }
  return texts;
}

export function matchesAgentTemplate(
  template: AgentTemplate,
  query: string,
): boolean {
  const needle = normalizeSearch(query.trim());
  if (needle === '') return true;
  return [template.name, template.description, template.origin.label].some(
    (field) => normalizeSearch(field).includes(needle),
  );
}

export type AgentTemplateGroup = {
  key: string;
  label: string;
  kind: SkillOriginKind;
  templates: AgentTemplate[];
};

const ORIGIN_PRIORITY: Partial<Record<SkillOriginKind, number>> = {
  own: 0,
  repository: 1,
};

function groupPriority(kind: SkillOriginKind): number {
  return ORIGIN_PRIORITY[kind] ?? 2;
}

export function groupAgentTemplates(
  templates: AgentTemplate[],
  query: string,
): AgentTemplateGroup[] {
  const groups = new Map<string, AgentTemplateGroup>();
  for (const template of templates) {
    if (!matchesAgentTemplate(template, query)) continue;
    const key = `${template.origin.kind}\u0000${template.origin.label}`;
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        label: template.origin.label,
        kind: template.origin.kind,
        templates: [],
      };
      groups.set(key, group);
    }
    group.templates.push(template);
  }
  const list = [...groups.values()];
  for (const group of list) {
    group.templates.sort(
      (a, b) =>
        a.name.localeCompare(b.name, 'es') || a.id.localeCompare(b.id),
    );
  }
  list.sort(
    (a, b) =>
      groupPriority(a.kind) - groupPriority(b.kind) ||
      a.label.localeCompare(b.label, 'es'),
  );
  return list;
}

export function copyModelChoice(
  choice: ModelChoice | null | undefined,
): ModelChoice | null {
  if (!choice) return null;
  const effort = normalizeEffort(choice.effort);
  return effort === null
    ? { cli: choice.cli, model: choice.model }
    : { cli: choice.cli, model: choice.model, effort };
}

export function parseAgentPaths(text: string): string[] {
  const seen = new Set<string>();
  const paths: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    const path = line.trim();
    if (path === '' || seen.has(path)) continue;
    seen.add(path);
    paths.push(path);
  }
  return paths;
}

export function defaultAgentSkillIds(
  skills: ActiveSkill[],
  kind: AgentKind,
): string[] {
  return skills
    .filter((skill) => skill.roles.includes(kind))
    .map((skill) => skill.id);
}

export function projectAgentSkillsText(
  agent: Pick<ProjectAgent, 'skills'>,
  skills: ActiveSkill[],
): string {
  const names = agent.skills
    .map((id) => skills.find((skill) => skill.id === id)?.name)
    .filter((name): name is string => typeof name === 'string' && name !== '');
  if (names.length === 0) return 'Sin skills';
  return `Skills: ${names.join(', ')}`;
}
