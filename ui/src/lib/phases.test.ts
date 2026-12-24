import { describe, expect, it } from 'vitest';
import type { Phase } from './api';
import {
  isWorkPhase,
  phaseStepText,
  runGroup,
  runLine,
  runStatusText,
} from './phases';

const workPhases: Phase[] = [
  { name: 'preparing' },
  { name: 'drafting' },
  { name: 'reviewingSpec' },
  { name: 'implementing', task: 1, attempt: 2 },
  { name: 'reviewingDiff' },
  { name: 'delivering' },
];

describe('textos de fase', () => {
  it('muestra «En pausa» en una fase de trabajo sin trabajar', () => {
    for (const phase of workPhases) {
      expect(runStatusText(phase, false)).toBe('En pausa');
      expect(isWorkPhase(phase)).toBe(true);
    }
  });

  it('muestra que trabaja cuando working es cierto', () => {
    for (const phase of workPhases) {
      expect(runStatusText(phase, true)).toBe('Trabajando');
    }
  });

  it('muestra las fases que esperan al usuario o han terminado', () => {
    expect(runStatusText({ name: 'awaitingSpec' }, false)).toBe(
      'Espera tu aprobación',
    );
    expect(runStatusText({ name: 'awaitingResult' }, false)).toBe(
      'Espera tu aprobación',
    );
    expect(runStatusText({ name: 'needsHelp' }, false)).toBe('Necesita ayuda');
    expect(runStatusText({ name: 'delivered' }, false)).toBe('Entregada');
    expect(runStatusText({ name: 'discarded' }, false)).toBe('Descartada');
    expect(isWorkPhase({ name: 'awaitingSpec' })).toBe(false);
    expect(isWorkPhase({ name: 'needsHelp' })).toBe(false);
    expect(isWorkPhase({ name: 'delivered' })).toBe(false);
  });

  it('nombra los pasos según el diseño', () => {
    expect(phaseStepText({ name: 'preparing' })).toBe('Preparar');
    expect(phaseStepText({ name: 'drafting' })).toBe('Proponer');
    expect(phaseStepText({ name: 'reviewingSpec' })).toBe('Revisar propuesta');
    expect(phaseStepText({ name: 'awaitingSpec' })).toBe('Tu aprobación');
    expect(phaseStepText({ name: 'implementing', task: 0, attempt: 1 })).toBe(
      'Implementar',
    );
    expect(phaseStepText({ name: 'reviewingDiff' })).toBe('Revisar resultado');
    expect(phaseStepText({ name: 'awaitingResult' })).toBe('Tu aprobación');
    expect(phaseStepText({ name: 'delivering' })).toBe('Entregar');
    expect(phaseStepText({ name: 'delivered' })).toBe('Entregada');
    expect(phaseStepText({ name: 'discarded' })).toBe('Descartada');
    expect(phaseStepText({ name: 'needsHelp' })).toBe('Necesita ayuda');
  });
});

describe('fases del alcance', () => {
  const run = (name: 'scoping' | 'awaitingScope') => ({
    phase: { name },
    working: true,
    taskCount: 0,
    stopped: false,
  });

  it('textos, grupo y fase de trabajo', () => {
    expect(runLine(run('scoping'))).toBe('Estudia el alcance');
    expect(phaseStepText({ name: 'scoping' })).toBe('Alcance');
    expect(isWorkPhase({ name: 'scoping' })).toBe(true);
    expect(runLine(run('awaitingScope'))).toBe('Decide el alcance');
    expect(runGroup(run('awaitingScope'))).toBe('Te esperan');
    expect(runStatusText({ name: 'awaitingScope' }, false)).toBe(
      'Espera tu aprobación',
    );
  });
});
