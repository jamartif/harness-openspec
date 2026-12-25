import type { ModelChoice } from './api';

const EFFORT_LABELS: Record<string, string> = {
  none: 'Ninguno',
  minimal: 'Mínimo',
  low: 'Bajo',
  medium: 'Medio',
  high: 'Alto',
  xhigh: 'Muy alto',
  max: 'Máximo',
};

/** Sin esfuerzo es `null`; una cadena vacía tampoco elige ninguno. */
export function normalizeEffort(effort: unknown): string | null {
  return typeof effort === 'string' && effort !== '' ? effort : null;
}

export function effortLabel(id: string): string {
  return Object.prototype.hasOwnProperty.call(EFFORT_LABELS, id)
    ? EFFORT_LABELS[id]
    : id;
}

export function sameChoice(
  a: ModelChoice | null | undefined,
  b: ModelChoice | null | undefined,
): boolean {
  if (!a || !b) return !a && !b;
  return (
    a.cli === b.cli &&
    a.model === b.model &&
    normalizeEffort(a.effort) === normalizeEffort(b.effort)
  );
}

export function choiceText(
  choice: Pick<ModelChoice, 'model' | 'effort'>,
): string {
  const effort = normalizeEffort(choice.effort);
  if (effort === null) return choice.model;
  return `${choice.model}, esfuerzo ${effortLabel(effort).toLowerCase()}`;
}
