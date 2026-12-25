import { beforeEach, describe, expect, it } from 'vitest';
import {
  ANSWERS_FIELD,
  clearAnswers,
  commentWithAnswers,
  loadAnswers,
  saveAnswers,
} from './answers';
import { getRunDraft, setRunDraft } from './drafts';

beforeEach(() => {
  localStorage.clear();
});

describe('answers', () => {
  it('guarda y carga las respuestas por el texto de la duda', () => {
    saveAnswers('r1', ['¿Desde qué importe?', '¿Qué países?'], [
      '50 €',
      'España',
    ]);
    expect(loadAnswers('r1', ['¿Desde qué importe?', '¿Qué países?'])).toEqual([
      '50 €',
      'España',
    ]);
    expect(
      loadAnswers('r1', ['¿Qué países?', '¿Desde qué importe?', '¿Nueva?']),
    ).toEqual(['España', '50 €', '']);

    saveAnswers('r1', ['¿Desde qué importe?', '¿Qué países?'], ['', '']);
    expect(getRunDraft('r1', ANSWERS_FIELD)).toBe('');
    expect(loadAnswers('r1', ['¿Qué países?'])).toEqual(['']);

    saveAnswers('r1', ['¿Qué países?'], ['UE']);
    clearAnswers('r1');
    expect(getRunDraft('r1', ANSWERS_FIELD)).toBe('');
    expect(loadAnswers('r1', ['¿Qué países?'])).toEqual(['']);
  });

  it('no hereda respuestas cuando cambian las dudas y tolera un borrador ilegible', () => {
    saveAnswers('r1', ['¿Vieja?'], ['Respuesta vieja']);
    expect(loadAnswers('r1', ['¿Nueva?'])).toEqual(['']);

    setRunDraft('r1', ANSWERS_FIELD, '{no es json');
    expect(loadAnswers('r1', ['¿Nueva?'])).toEqual(['']);

    setRunDraft('r1', ANSWERS_FIELD, JSON.stringify(['no es objeto']));
    expect(loadAnswers('r1', ['¿Nueva?'])).toEqual(['']);

    setRunDraft(
      'r1',
      ANSWERS_FIELD,
      JSON.stringify({ '¿Nueva?': 42, '¿Otra?': 'válida' }),
    );
    expect(loadAnswers('r1', ['¿Nueva?', '¿Otra?'])).toEqual(['', 'válida']);
  });

  it('compone solo las respuestas o con comentario y sangra las líneas siguientes', () => {
    expect(
      commentWithAnswers('', ['¿Qué países?'], ['España']),
    ).toBe('Respuestas a tus dudas:\n- Duda: ¿Qué países?\n  Respuesta: España');

    expect(
      commentWithAnswers('  Cambia el enfoque  ', ['¿Qué países?'], [
        'España\nPortugal',
      ]),
    ).toBe(
      [
        'Cambia el enfoque',
        '',
        'Respuestas a tus dudas:',
        '- Duda: ¿Qué países?',
        '  Respuesta: España',
        '  Portugal',
      ].join('\n'),
    );

    expect(
      commentWithAnswers('', ['¿Desde qué\nimporte?'], ['50 €']),
    ).toBe(
      'Respuestas a tus dudas:\n- Duda: ¿Desde qué importe?\n  Respuesta: 50 €',
    );
    expect(commentWithAnswers('', ['¿X?'], ['  '])).toBe('');
    expect(commentWithAnswers('Solo comentario', ['¿X?'], [''])).toBe(
      'Solo comentario',
    );
  });
});
