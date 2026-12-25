import { describe, expect, it } from 'vitest';
import type { CallRecord, Role } from './api';
import { lastRound, spent, spendingText } from './spending';

function call(role: Role, costUsd: number | null = 1): CallRecord {
  return {
    role,
    choice: { cli: 'claude', model: 'modelo' },
    usage: { costUsd, inputTokens: null, outputTokens: null },
    durationMs: 1000,
    ok: true,
  };
}

const d = (costUsd: number | null = 1) => call('drafter', costUsd);
const r = (costUsd: number | null = 1) => call('reviewer', costUsd);
const i = (costUsd: number | null = 1) => call('implementer', costUsd);

describe('spent', () => {
  it('devuelve sumas nulas sin llamadas', () => {
    expect(spent([])).toEqual({ known: null, unknown: 0 });
    expect(spent(undefined)).toEqual({ known: null, unknown: 0 });
    expect(spent(null)).toEqual({ known: null, unknown: 0 });
  });

  it('suma los costes conocidos y cuenta los que faltan', () => {
    expect(spent([d(0.5), r(null), i(1.25)])).toEqual({
      known: 1.75,
      unknown: 1,
    });
  });

  it('considera conocido un coste de cero', () => {
    expect(spent([d(0), r(0)])).toEqual({ known: 0, unknown: 0 });
  });

  it('deja la suma en nulo si ninguna llamada informa del coste', () => {
    expect(spent([d(null), r(null)])).toEqual({ known: null, unknown: 2 });
  });
});

describe('lastRound', () => {
  it('toma el tramo de redacción y el de revisión de la última ronda', () => {
    expect(lastRound([d(1), r(2), r(3)])).toEqual({
      draft: { known: 1, unknown: 0 },
      review: { known: 5, unknown: 0 },
    });
  });

  it('se queda con la última redacción y su revisión tras varias rondas', () => {
    expect(lastRound([d(1), r(2), r(3), d(4), r(5), r(6)])).toEqual({
      draft: { known: 4, unknown: 0 },
      review: { known: 11, unknown: 0 },
    });
  });

  it('mantiene la revisión anterior si la última redacción aún no se revisó', () => {
    expect(lastRound([d(1), r(2), r(3), d(4)])).toEqual({
      draft: { known: 4, unknown: 0 },
      review: { known: 5, unknown: 0 },
    });
  });

  it('junta los reintentos seguidos en un solo tramo', () => {
    expect(lastRound([d(1), d(2), r(3), r(4), r(5)])).toEqual({
      draft: { known: 3, unknown: 0 },
      review: { known: 12, unknown: 0 },
    });
  });

  it('no confunde la revisión del código con la de la propuesta', () => {
    expect(lastRound([d(1), r(2), r(3), i(4), i(5), r(6)])).toEqual({
      draft: { known: 1, unknown: 0 },
      review: { known: 5, unknown: 0 },
    });
    expect(lastRound([d(1), r(2), r(3), i(4), r(5), d(6), r(7), r(8)])).toEqual(
      {
        draft: { known: 6, unknown: 0 },
        review: { known: 15, unknown: 0 },
      },
    );
  });

  it('devuelve tramos nulos si no hay redacción, revisión o llamadas', () => {
    expect(lastRound([d(1)])).toEqual({
      draft: { known: 1, unknown: 0 },
      review: null,
    });
    expect(lastRound([])).toEqual({ draft: null, review: null });
    expect(lastRound(undefined)).toEqual({ draft: null, review: null });
    expect(lastRound([r(1), d(2)])).toEqual({
      draft: { known: 2, unknown: 0 },
      review: null,
    });
    expect(lastRound([d(1), i(2), r(3)])).toEqual({
      draft: { known: 1, unknown: 0 },
      review: null,
    });
  });

  it('cuenta las llamadas sin coste dentro de cada tramo', () => {
    expect(lastRound([d(1), d(null), r(2), r(null)])).toEqual({
      draft: { known: 1, unknown: 1 },
      review: { known: 2, unknown: 1 },
    });
    expect(lastRound([d(null), r(null)])).toEqual({
      draft: { known: null, unknown: 1 },
      review: { known: null, unknown: 1 },
    });
  });
});

describe('spendingText', () => {
  it('no muestra nada si no hay llamadas o ningún coste conocido', () => {
    expect(spendingText([], { round: true })).toEqual([]);
    expect(spendingText(undefined, { round: true })).toEqual([]);
    expect(spendingText([d(null), r(null)], { round: true })).toEqual([]);
  });

  it('resume lo gastado y, en la propuesta, la última redacción y revisión', () => {
    const calls = [d(1.03), r(2.17), i(3.22)];
    expect(spendingText(calls, { round: false })).toEqual([
      'Llevas gastados 6,42 USD en esta petición.',
    ]);
    expect(spendingText(calls, { round: true })).toEqual([
      'Llevas gastados 6,42 USD en esta petición.',
      'La última vez, redactarla costó 1,03 USD y revisarla 2,17 USD.',
    ]);
  });

  it('presenta el gasto como mínimo y dice cuántas llamadas faltan', () => {
    expect(
      spendingText(
        [i(1.03), i(2.17), i(3.22), i(null), i(null), i(null)],
        { round: true },
      ),
    ).toEqual([
      'Llevas gastados al menos 6,42 USD en esta petición: 3 llamadas no informan del coste.',
    ]);
    expect(
      spendingText([d(1.03), r(null)], { round: true }),
    ).toEqual([
      'Llevas gastados al menos 1,03 USD en esta petición: 1 llamada no informa del coste.',
      'La última vez, redactarla costó 1,03 USD.',
    ]);
  });

  it('trata un coste de cero como conocido', () => {
    expect(spendingText([d(0), r(0)], { round: true })).toEqual([
      'Llevas gastados 0,00 USD en esta petición.',
      'La última vez, redactarla costó 0,00 USD y revisarla 0,00 USD.',
    ]);
  });

  it('omite el tramo sin coste conocido y conserva el otro', () => {
    expect(spendingText([d(null), r(2.17)], { round: true })).toEqual([
      'Llevas gastados al menos 2,17 USD en esta petición: 1 llamada no informa del coste.',
      'La última vez, revisarla costó 2,17 USD.',
    ]);
    expect(spendingText([d(1.03), r(null)], { round: true })).toEqual([
      'Llevas gastados al menos 1,03 USD en esta petición: 1 llamada no informa del coste.',
      'La última vez, redactarla costó 1,03 USD.',
    ]);
  });

  it('marca con al menos los tramos que tienen llamadas sin coste', () => {
    expect(
      spendingText([d(1.03), d(null), r(2.17), r(null)], { round: true }),
    ).toEqual([
      'Llevas gastados al menos 3,20 USD en esta petición: 2 llamadas no informan del coste.',
      'La última vez, redactarla costó al menos 1,03 USD y revisarla al menos 2,17 USD.',
    ]);
  });

  it('no añade la frase de la última vez si no hay tramos ni se pide', () => {
    expect(spendingText([i(6.42)], { round: true })).toEqual([
      'Llevas gastados 6,42 USD en esta petición.',
    ]);
    expect(spendingText([d(1.03), r(2.17)], { round: false })).toEqual([
      'Llevas gastados 3,20 USD en esta petición.',
    ]);
  });
});
