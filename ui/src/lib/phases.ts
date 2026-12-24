import type { Depth, Phase, RunSummary } from './api';

export type WorkPhaseName =
  | 'preparing'
  | 'scoping'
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
    case 'scoping':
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
    case 'awaitingScope':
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
    case 'scoping':
      return 'Alcance';
    case 'awaitingScope':
      return 'Tu aprobación';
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

export const FULL_TRACK_STEPS = [
  'Preparar',
  'Alcance',
  'Tu decisión',
  ...TRACK_STEPS.slice(1),
] as const;

export function trackSteps(depth?: Depth): readonly string[] {
  return depth === 'full' ? FULL_TRACK_STEPS : TRACK_STEPS;
}

/**
 * Índice del paso actual dentro de `trackSteps(depth)`. `delivered` devuelve
 * el número de pasos porque todos están hechos; `discarded` devuelve `null`
 * porque no hay vía.
 */
export function trackStep(
  phase: Phase,
  resumePhase: Phase | null = null,
  depth?: Depth,
): number | null {
  if (phase.name === 'needsHelp') {
    if (resumePhase === null || resumePhase.name === 'needsHelp') return 0;
    return trackStep(resumePhase, null, depth);
  }
  // En la completa, el alcance añade dos pasos tras «Preparar».
  const extra = depth === 'full' ? 2 : 0;
  switch (phase.name) {
    case 'preparing':
      return 0;
    case 'scoping':
      return 1;
    case 'awaitingScope':
      return 2;
    case 'drafting':
    case 'reviewingSpec':
      return extra + 1;
    case 'awaitingSpec':
      return extra + 2;
    case 'implementing':
      return extra + 3;
    case 'reviewingDiff':
      return extra + 4;
    case 'awaitingResult':
      return extra + 5;
    case 'delivering':
      return extra + 6;
    case 'delivered':
      return trackSteps(depth).length;
    case 'discarded':
      return null;
  }
}

function workLine(phase: Phase, taskCount: number): string {
  switch (phase.name) {
    case 'preparing':
      return 'Prepara el proyecto';
    case 'scoping':
      return 'Estudia el alcance';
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
    case 'awaitingScope':
      return { line: 'Decide el alcance', group: 'Te esperan' };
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
