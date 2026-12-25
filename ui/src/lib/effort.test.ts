import { describe, expect, it } from 'vitest';
import {
  choiceText,
  effortLabel,
  normalizeEffort,
  sameChoice,
} from './effort';
import { effectiveEscalation } from './usage';
import type { ModelChoice, Models } from './api';

describe('effort', () => {
  it('etiqueta los niveles conocidos y deja su identificador a los demás', () => {
    expect(effortLabel('none')).toBe('Ninguno');
    expect(effortLabel('minimal')).toBe('Mínimo');
    expect(effortLabel('low')).toBe('Bajo');
    expect(effortLabel('medium')).toBe('Medio');
    expect(effortLabel('high')).toBe('Alto');
    expect(effortLabel('xhigh')).toBe('Muy alto');
    expect(effortLabel('max')).toBe('Máximo');
    expect(effortLabel('thinking')).toBe('thinking');
  });

  it('sin definir, null y cadena vacía son el mismo esfuerzo', () => {
    expect(normalizeEffort(undefined)).toBeNull();
    expect(normalizeEffort(null)).toBeNull();
    expect(normalizeEffort('')).toBeNull();
    expect(normalizeEffort('high')).toBe('high');

    const a: ModelChoice = { cli: 'claude', model: 'opus' };
    const b: ModelChoice = { cli: 'claude', model: 'opus', effort: null };
    expect(sameChoice(a, b)).toBe(true);
    expect(sameChoice(a, { ...a, effort: 'high' })).toBe(false);
    expect(
      sameChoice({ ...a, effort: 'high' }, { ...a, effort: 'low' }),
    ).toBe(false);
    expect(sameChoice(null, null)).toBe(true);
    expect(sameChoice(a, null)).toBe(false);
  });

  it('compone el texto de una elección con y sin esfuerzo', () => {
    expect(choiceText({ model: 'claude-opus-5-6' })).toBe('claude-opus-5-6');
    expect(choiceText({ model: 'claude-opus-5-6', effort: null })).toBe(
      'claude-opus-5-6',
    );
    expect(choiceText({ model: 'claude-opus-5-6', effort: 'high' })).toBe(
      'claude-opus-5-6, esfuerzo alto',
    );
    expect(choiceText({ model: 'claude-opus-5-6', effort: 'xhigh' })).toBe(
      'claude-opus-5-6, esfuerzo muy alto',
    );
    expect(choiceText({ model: 'claude-opus-5-6', effort: 'thinking' })).toBe(
      'claude-opus-5-6, esfuerzo thinking',
    );
  });

  it('el mismo modelo con otro esfuerzo sí es un refuerzo efectivo', () => {
    const base: Models = {
      drafter: { cli: 'claude', model: 'opus' },
      reviewer: { cli: 'claude', model: 'opus' },
      implementer: { cli: 'claude', model: 'opus' },
      escalation: { cli: 'claude', model: 'opus', effort: 'high' },
    };
    expect(effectiveEscalation(base)).toEqual(base.escalation);
    expect(
      effectiveEscalation({
        ...base,
        escalation: { cli: 'claude', model: 'opus' },
      }),
    ).toBeNull();
  });
});
