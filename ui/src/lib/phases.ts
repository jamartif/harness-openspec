import type { Phase } from './api';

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
