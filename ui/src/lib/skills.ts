import type {
  ActiveSkill,
  Role,
  SkillInfo,
  SkillOriginKind,
  SkillProblem,
} from './api';
import { integer } from './format';

export const SKILL_ROLES: ReadonlyArray<{ role: Role; label: string }> = [
  { role: 'drafter', label: 'Redactar' },
  { role: 'implementer', label: 'Implementar' },
  { role: 'reviewer', label: 'Revisar' },
];

export function roleLabel(role: Role): string {
  return SKILL_ROLES.find((option) => option.role === role)?.label ?? role;
}

export function rolesText(roles: Role[]): string {
  const known = SKILL_ROLES.filter((option) =>
    roles.includes(option.role),
  ).map((option) => option.label.toLowerCase());
  for (const role of roles) {
    if (!SKILL_ROLES.some((option) => option.role === role)) {
      known.push(role);
    }
  }
  if (known.length === 0) return 'solo para agentes';
  return known.length > 1
    ? `${known.slice(0, -1).join(', ')} y ${known[known.length - 1]}`
    : known.join('');
}

/** Caracteres entre 4, redondeado a la centena, mínimo 100. */
export function skillTokens(chars: number): number {
  if (!Number.isFinite(chars) || chars <= 0) return 100;
  return Math.max(100, Math.round(chars / 400) * 100);
}

export function activeSkillChars(
  skill: Pick<ActiveSkill, 'instructionsChars' | 'documentsChars' | 'includeDocuments'>,
): number {
  return (
    skill.instructionsChars + (skill.includeDocuments ? skill.documentsChars : 0)
  );
}

export function activeSkillTokens(
  skill: Pick<ActiveSkill, 'instructionsChars' | 'documentsChars' | 'includeDocuments'>,
): number {
  return skillTokens(activeSkillChars(skill));
}

export function normalizeSearch(value: string): string {
  return value
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase();
}

export function matchesSkill(skill: SkillInfo, query: string): boolean {
  const needle = normalizeSearch(query.trim());
  if (needle === '') return true;
  return [skill.name, skill.description, skill.origin.label].some((field) =>
    normalizeSearch(field).includes(needle),
  );
}

export type SkillGroup = {
  key: string;
  label: string;
  kind: SkillOriginKind;
  skills: SkillInfo[];
};

const ORIGIN_PRIORITY: Partial<Record<SkillOriginKind, number>> = {
  own: 0,
  repository: 1,
};

function groupPriority(kind: SkillOriginKind): number {
  return ORIGIN_PRIORITY[kind] ?? 2;
}

export function groupSkills(skills: SkillInfo[], query: string): SkillGroup[] {
  const groups = new Map<string, SkillGroup>();
  for (const skill of skills) {
    if (!matchesSkill(skill, query)) continue;
    const key = `${skill.origin.kind}\u0000${skill.origin.label}`;
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        label: skill.origin.label,
        kind: skill.origin.kind,
        skills: [],
      };
      groups.set(key, group);
    }
    group.skills.push(skill);
  }
  const list = [...groups.values()];
  for (const group of list) {
    group.skills.sort(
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

export function problemText(problem: SkillProblem): string {
  switch (problem) {
    case 'unreadable':
      return 'No se puede leer.';
    case 'tooLarge':
      return 'El archivo SKILL.md supera el tamaño permitido.';
    case 'empty':
      return 'No tiene instrucciones.';
  }
}

export function skillWarnings(skill: SkillInfo): string[] {
  const texts: string[] = [];
  if (skill.warnings.includes('commands')) {
    texts.push(
      'Pide ejecutar comandos. Los agentes no tienen terminal: esa parte no funcionará.',
    );
  }
  if (skill.warnings.includes('tools')) {
    texts.push('Pide herramientas propias. No se le darán.');
  }
  if (skill.warnings.includes('files')) {
    texts.push(
      skill.omittedCount === 1
        ? '1 archivo no se entrega (script, imagen u otro).'
        : `${integer(skill.omittedCount)} archivos no se entregan (scripts, imágenes u otros).`,
    );
  }
  if (skill.origin.kind === 'repository') {
    texts.push(
      'Viene del repositorio: la ha escrito quien pueda cambiarlo. Léela antes de activarla.',
    );
  }
  return texts;
}

export function hasDocuments(
  skill: Pick<ActiveSkill, 'documentsChars'>,
  info?: SkillInfo | null,
): boolean {
  return (info?.documents.length ?? 0) > 0 || skill.documentsChars > 0;
}

export function activeDocumentsLabel(
  skill: Pick<ActiveSkill, 'documentsChars'>,
  info?: SkillInfo | null,
): string {
  const count = info?.documents.length ?? 0;
  if (count === 1) return 'Incluir su documento';
  if (count > 0) {
    return `Incluir sus ${integer(count)} documentos`;
  }
  return 'Incluir sus documentos';
}
