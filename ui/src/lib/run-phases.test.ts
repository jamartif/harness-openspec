import { describe, expect, it } from 'vitest';
import type { Phase } from './api';
import {
  isWaiting,
  runGroup,
  runLine,
  trackStep,
  type RunLike,
} from './phases';

function makeRun(
  phase: Phase,
  overrides: Partial<Omit<RunLike, 'phase'>> = {},
): RunLike {
  return {
    phase,
    working: false,
    taskCount: 0,
    stopped: false,
    ...overrides,
  };
}

describe('runLine y runGroup', () => {
  it('cubre cada estado de la tabla', () => {
    const cases: Array<{
      run: RunLike;
      line: string;
      group: string;
      waiting: boolean;
    }> = [
      {
        run: makeRun({ name: 'awaitingSpec' }),
        line: 'Revisa la propuesta',
        group: 'Te esperan',
        waiting: true,
      },
      {
        run: makeRun({ name: 'awaitingResult' }),
        line: 'Revisa el resultado',
        group: 'Te esperan',
        waiting: true,
      },
      {
        run: makeRun({ name: 'needsHelp' }),
        line: 'Necesita tu ayuda',
        group: 'Te esperan',
        waiting: true,
      },
      {
        run: makeRun({ name: 'preparing' }, { working: true }),
        line: 'Prepara el proyecto',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun({ name: 'drafting' }, { working: true }),
        line: 'Redacta la propuesta',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun({ name: 'reviewingSpec' }, { working: true }),
        line: 'Revisa la propuesta con otro agente',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun(
          { name: 'implementing', task: 1, attempt: 1 },
          { working: true, taskCount: 3 },
        ),
        line: 'Implementa la tarea 2 de 3',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun({ name: 'reviewingDiff' }, { working: true }),
        line: 'Revisa el código con otro agente',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun({ name: 'delivering' }, { working: true }),
        line: 'Crea la rama',
        group: 'En marcha',
        waiting: false,
      },
      {
        run: makeRun({ name: 'preparing' }, { stopped: true }),
        line: 'Se detuvo por un error',
        group: 'Te esperan',
        waiting: true,
      },
      {
        run: makeRun({ name: 'implementing', task: 1, attempt: 1 }),
        line: 'En pausa',
        group: 'En pausa',
        waiting: false,
      },
      {
        run: makeRun({ name: 'delivered' }),
        line: 'Entregada',
        group: 'Terminadas',
        waiting: false,
      },
      {
        run: makeRun({ name: 'discarded' }),
        line: 'Descartada',
        group: 'Terminadas',
        waiting: false,
      },
    ];

    for (const item of cases) {
      expect(runLine(item.run)).toBe(item.line);
      expect(runGroup(item.run)).toBe(item.group);
      expect(isWaiting(item.run)).toBe(item.waiting);
    }
  });

  it('un trabajo en pausa sigue estando en pausa aunque no trabaje', () => {
    for (const phase of [
      { name: 'preparing' },
      { name: 'drafting' },
      { name: 'reviewingSpec' },
      { name: 'implementing', task: 1, attempt: 1 },
      { name: 'reviewingDiff' },
      { name: 'delivering' },
    ] satisfies Phase[]) {
      const run = makeRun(phase, { working: false });
      expect(runLine(run)).toBe('En pausa');
      expect(runGroup(run)).toBe('En pausa');
      expect(isWaiting(run)).toBe(false);
    }
  });
});

describe('trackStep', () => {
  it('coloca cada fase en su paso', () => {
    expect(trackStep({ name: 'preparing' })).toBe(0);
    expect(trackStep({ name: 'drafting' })).toBe(1);
    expect(trackStep({ name: 'reviewingSpec' })).toBe(1);
    expect(trackStep({ name: 'awaitingSpec' })).toBe(2);
    expect(trackStep({ name: 'implementing', task: 1, attempt: 1 })).toBe(3);
    expect(trackStep({ name: 'reviewingDiff' })).toBe(4);
    expect(trackStep({ name: 'awaitingResult' })).toBe(5);
    expect(trackStep({ name: 'delivering' })).toBe(6);
    expect(trackStep({ name: 'delivered' })).toBe(7);
    expect(trackStep({ name: 'discarded' })).toBeNull();
  });

  it('necesita ayuda usa el paso de resumePhase', () => {
    expect(
      trackStep({ name: 'needsHelp' }, { name: 'preparing' }),
    ).toBe(0);
    expect(
      trackStep({ name: 'needsHelp' }, { name: 'reviewingSpec' }),
    ).toBe(1);
    expect(
      trackStep({ name: 'needsHelp' }, { name: 'awaitingSpec' }),
    ).toBe(2);
    expect(
      trackStep(
        { name: 'needsHelp' },
        { name: 'implementing', task: 1, attempt: 1 },
      ),
    ).toBe(3);
    expect(
      trackStep({ name: 'needsHelp' }, { name: 'awaitingResult' }),
    ).toBe(5);
    expect(trackStep({ name: 'needsHelp' })).toBe(0);
  });
});
