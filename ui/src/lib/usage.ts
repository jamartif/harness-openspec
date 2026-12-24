import type { AttemptRecord, ModelChoice, Models, Run } from './api';
import { cost, integer } from './format';

function unreported(count: number): string {
  if (count === 0) return '';
  const noun = count === 1 ? 'llamada' : 'llamadas';
  return ` y ${integer(count)} ${noun} sin informar`;
}

/** Los datos sin informar se cuentan aparte, nunca como cero. */
export function tokensText(
  value: number,
  total: number,
  missing: number,
  calls: number,
): string {
  if (total === 0 && missing === calls && missing > 0) return 'desconocido';
  return `${integer(Math.round(value))}${unreported(missing)}`;
}

export function costText(value: number | null, missing: number): string {
  if (value === null) return 'desconocido';
  return `${cost(value)}${unreported(missing)}`;
}

/** El refuerzo que de verdad puede actuar: distinto del que implementa. */
export function effectiveEscalation(models: Models): ModelChoice | null {
  const escalation = models.escalation;
  if (!escalation) return null;
  const { cli, model } = models.implementer;
  return escalation.cli === cli && escalation.model === model
    ? null
    : escalation;
}

export type TaskCounts = {
  tasks: number;
  firstTry: number;
  escalated: number;
};

/** Mismas reglas que el informe de uso (design.md, sección 5). */
export function taskCounts(run: Run): TaskCounts | null {
  if (!run.attemptsComplete || !run.attempts) return null;
  const attempts: AttemptRecord[] = run.attempts;
  const passed = attempts.filter((record) => record.passed);
  if (passed.length === 0) return null;
  return {
    tasks: passed.length,
    firstTry: attempts.filter(
      (record, index) =>
        record.passed &&
        record.attempt === 1 &&
        (index === 0 || attempts[index - 1].passed),
    ).length,
    escalated: passed.filter((record) => record.escalated).length,
  };
}
