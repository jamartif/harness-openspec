import type { Phase, RunSummary } from './api';

export type WorkPhaseName =
  | 'preparing'
  | 'drafting'
  | 'reviewingSpec'
  | 'implementing'
  | 'reviewingDiff'
  | 'delivering';

export function isWorkPhase(
  phase: Phase,
): phase is Extract<Phase, { name: WorkPhaseName }> {
  switch (phase.name) {
    case 'preparing':
    case 'drafting':
    case 'reviewingSpec':
    case 'implementing':
    case 'reviewingDiff':
    case 'delivering':
      return true;
    default:
      return false;
  }
}

export function runStatusText(phase: Phase, working: boolean): string {
  switch (phase.name) {
    case 'awaitingSpec':
    case 'awaitingResult':
      return 'Espera tu aprobación';
    case 'needsHelp':
      return 'Necesita ayuda';
    case 'delivered':
      return 'Entregada';
    case 'discarded':
      return 'Descartada';
    default:
      return working ? 'Trabajando' : 'En pausa';
  }
}

export function phaseStepText(phase: Phase): string {
  switch (phase.name) {
    case 'preparing':
      return 'Preparar';
    case 'drafting':
      return 'Proponer';
    case 'reviewingSpec':
      return 'Revisar propuesta';
    case 'awaitingSpec':
      return 'Tu aprobación';
    case 'implementing':
      return 'Implementar';
    case 'reviewingDiff':
      return 'Revisar resultado';
    case 'awaitingResult':
      return 'Tu aprobación';
    case 'delivering':
      return 'Entregar';
    case 'delivered':
      return 'Entregada';
    case 'discarded':
      return 'Descartada';
    case 'needsHelp':
      return 'Necesita ayuda';
  }
}

export type RunLike = Pick<
  RunSummary,
  'phase' | 'working' | 'taskCount' | 'stopped'
>;

export type RunGroup = 'Te esperan' | 'En marcha' | 'En pausa' | 'Terminadas';

export const TRACK_STEPS = [
  'Preparar',
  'Proponer',
  'Tu decisión',
  'Implementar',
  'Revisar',
  'Tu decisión',
  'Entregar',
] as const;

/**
 * Índice del paso actual de la vía (0 a 6). `delivered` devuelve 7 porque
 * todos los pasos están hechos; `discarded` devuelve `null` porque no hay vía.
 */
export function trackStep(
  phase: Phase,
  resumePhase: Phase | null = null,
): number | null {
  if (phase.name === 'needsHelp') {
    if (resumePhase === null || resumePhase.name === 'needsHelp') return 0;
    return trackStep(resumePhase, null);
  }
  switch (phase.name) {
    case 'preparing':
      return 0;
    case 'drafting':
    case 'reviewingSpec':
      return 1;
    case 'awaitingSpec':
      return 2;
    case 'implementing':
      return 3;
    case 'reviewingDiff':
      return 4;
    case 'awaitingResult':
      return 5;
    case 'delivering':
      return 6;
    case 'delivered':
      return TRACK_STEPS.length;
    case 'discarded':
      return null;
  }
}

function workLine(phase: Phase, taskCount: number): string {
  switch (phase.name) {
    case 'preparing':
      return 'Prepara el proyecto';
    case 'drafting':
      return 'Redacta la propuesta';
    case 'reviewingSpec':
      return 'Revisa la propuesta con otro agente';
    case 'implementing':
      return taskCount > 0
        ? `Implementa la tarea ${phase.task + 1} de ${taskCount}`
        : `Implementa la tarea ${phase.task + 1}`;
    case 'reviewingDiff':
      return 'Revisa el código con otro agente';
    case 'delivering':
      return 'Crea la rama';
    default:
      return '';
  }
}

function classifyRun(run: RunLike): { line: string; group: RunGroup } {
  switch (run.phase.name) {
    case 'awaitingSpec':
      return { line: 'Revisa la propuesta', group: 'Te esperan' };
    case 'awaitingResult':
      return { line: 'Revisa el resultado', group: 'Te esperan' };
    case 'needsHelp':
      return { line: 'Necesita tu ayuda', group: 'Te esperan' };
    case 'delivered':
      return { line: 'Entregada', group: 'Terminadas' };
    case 'discarded':
      return { line: 'Descartada', group: 'Terminadas' };
    default:
      if (run.stopped) {
        return { line: 'Se detuvo por un error', group: 'Te esperan' };
      }
      if (!run.working) {
        return { line: 'En pausa', group: 'En pausa' };
      }
      return {
        line: workLine(run.phase, run.taskCount),
        group: 'En marcha',
      };
  }
}

export function isWaiting(run: RunLike): boolean {
  return classifyRun(run).group === 'Te esperan';
}

export function runGroup(run: RunLike): RunGroup {
  return classifyRun(run).group;
}

export function runLine(run: RunLike): string {
  return classifyRun(run).line;
}
