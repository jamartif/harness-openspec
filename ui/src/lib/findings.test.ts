import { describe, expect, it } from 'vitest';
import type { Finding } from './api';
import {
  FINDING_SOURCE_KEY,
  findingKey,
  findingRefs,
  groupFindings,
  joinReviewers,
  keywords,
  normQuote,
  sameFinding,
  type SourcedFinding,
} from './findings';

function finding(overrides: Partial<Finding> = {}): Finding {
  return {
    blocking: false,
    quote: 'El envío es gratis a partir de 50 €',
    problem: 'El requisito fija 50 € pero el código usa 40 €',
    suggestion: '',
    ...overrides,
  };
}

function sourced(
  sourceId: string,
  reviewer: string,
  overrides: Partial<Finding> = {},
): SourcedFinding {
  return { sourceId, reviewer, finding: finding(overrides) };
}

function withSource(item: Finding, source: string): Finding {
  const copy = { ...item };
  Object.defineProperty(copy, FINDING_SOURCE_KEY, {
    value: source,
    enumerable: false,
  });
  return copy;
}

describe('joinReviewers', () => {
  it('une nombres en español con coma y y', () => {
    expect(joinReviewers([])).toBe('');
    expect(joinReviewers(['Comprensión'])).toBe('Comprensión');
    expect(joinReviewers(['Comprensión', 'Diseño'])).toBe(
      'Comprensión y Diseño',
    );
    expect(
      joinReviewers(['Comprensión', 'Simplicidad', 'Diseño']),
    ).toBe('Comprensión, Simplicidad y Diseño');
  });
});

describe('sameFinding', () => {
  it('normaliza tildes, mayúsculas y prefijos de escenario', () => {
    expect(normQuote('- **THEN** el envío es GRATIS desde 50 €')).toBe(
      'el envio es gratis desde 50',
    );
    expect(normQuote('When then AND el envío es gratis')).toBe(
      'el envio es gratis',
    );
    expect(keywords('La especificación define el valor NaN e Infinity')).toEqual(
      new Set(['nan', 'infinity']),
    );
    expect(
      sameFinding(
        finding({
          quote: '- **THEN** El envío es gratis desde 50 €',
          problem: 'El requisito fija 50 € pero se cobra 40 €',
        }),
        finding({
          quote: 'when el envio es gratis desde 50 €',
          problem: 'El requisito fija 50 € pero se cobra 40 €',
        }),
      ),
    ).toBe(true);
  });

  it('considera equivalentes problemas con NaN e Infinity sobre citas relacionadas', () => {
    const a = finding({
      quote: 'La distancia devuelve NaN cuando falta la coordenada',
      problem: 'Devuelve NaN e Infinity sin validar la entrada',
    });
    const b = finding({
      quote: 'La distancia devuelve NaN cuando falta la coordenada',
      problem: 'Retorna NaN o Infinity en lugar de fallar',
    });
    expect(sameFinding(a, b)).toBe(true);
  });

  it('no agrupa citas y problemas que no coinciden', () => {
    const a = finding({
      quote: 'El envío es gratis a partir de 50 €',
      problem: 'El requisito fija 50 € pero el código usa 40 €',
    });
    const b = finding({
      quote: 'Los pedidos llevan un recargo de 5 €',
      problem: 'La facturación aplica el IVA dos veces',
    });
    expect(sameFinding(a, b)).toBe(false);
  });
});

describe('groupFindings', () => {
  it('agrupa a cuatro revisores que coinciden en la misma cita', () => {
    const result = groupFindings([
      sourced('comprehension:', 'Comprensión', {
        suggestion: '',
      }),
      sourced('simplicity:', 'Simplicidad', {
        blocking: true,
        problem: 'El requisito fija 50 € pero el código usa 40 €',
      }),
      sourced('design:', 'Diseño', {
        problem: 'El requisito fija 50 € pero el código usa 40 €',
      }),
      sourced('readiness:', 'Preparación', {
        problem: 'El requisito fija 50 € pero el código usa 40 €',
      }),
    ]);

    expect(result).toHaveLength(1);
    const grouped = result[0];
    expect(grouped.blocking).toBe(true);
    expect(grouped.reviewers).toEqual([
      'Comprensión',
      'Simplicidad',
      'Diseño',
      'Preparación',
    ]);
    expect(grouped.variants).toHaveLength(3);
    expect(grouped.variants!.map((variant) => variant.reviewer)).toEqual([
      'Comprensión',
      'Diseño',
      'Preparación',
    ]);
  });

  it('toma el primer bloqueante como representante y presta la primera sugerencia no vacía', () => {
    const result = groupFindings([
      sourced('a:', 'Comprensión', {
        quote: '- **THEN** El envío es gratis a partir de 50 €',
        suggestion: '   ',
      }),
      sourced('b:', 'Simplicidad', {
        quote: 'When El envío es gratis a partir de 50 €',
        suggestion: 'Usa la constante compartida',
      }),
      sourced('c:', 'Diseño', {
        quote: 'El envío es gratis a partir de 50 €',
        blocking: true,
        problem: 'El requisito fija 50 € pero el código usa 40 €',
        suggestion: '',
      }),
    ]);

    expect(result).toHaveLength(1);
    expect(result[0].blocking).toBe(true);
    expect(result[0].quote).toBe('El envío es gratis a partir de 50 €');
    // El representante es el primer bloqueante (Diseño), sin sugerencia;
    // toma la primera sugerencia no vacía de los demás.
    expect(result[0].suggestion).toBe('Usa la constante compartida');
    expect(result[0].variants!.map((variant) => variant.reviewer)).toEqual([
      'Comprensión',
      'Simplicidad',
    ]);
  });

  it('nunca fusiona dos hallazgos del mismo revisor aunque coincidan entre sí', () => {
    const result = groupFindings([
      sourced('comprehension:', 'Comprensión'),
      sourced('comprehension:', 'Comprensión'),
      sourced('design:', 'Diseño'),
    ]);

    expect(result).toHaveLength(2);
    expect(result[0].reviewers).toEqual(['Comprensión', 'Diseño']);
    expect(result[1].reviewers).toBeUndefined();
  });

  it('mantiene separados dos hallazgos del mismo revisor que coinciden con otros distintos', () => {
    const result = groupFindings([
      sourced('a:', 'Revisor A', { quote: 'El envío es gratis a partir de 50 €' }),
      sourced('a:', 'Revisor A', { quote: 'La factura incluye un recargo por gestión' }),
      sourced('b:', 'Revisor B', { quote: 'El envío es gratis a partir de 50 €' }),
      sourced('c:', 'Revisor C', { quote: 'La factura incluye un recargo por gestión' }),
    ]);

    expect(result).toHaveLength(2);
    expect(result.map((item) => item.reviewers)).toEqual([
      ['Revisor A', 'Revisor B'],
      ['Revisor A', 'Revisor C'],
    ]);
  });

  it('pone los bloqueantes primero manteniendo el orden de aparición', () => {
    const result = groupFindings([
      sourced('a:', 'Comprensión', {
        quote: 'El primer aviso menor es este texto',
        problem: 'Aviso de formato en el encabezado',
      }),
      sourced('b:', 'Diseño', {
        quote: 'El segundo aviso bloqueante es este',
        problem: 'Aviso bloqueante',
        blocking: true,
      }),
      sourced('c:', 'Preparación', {
        quote: 'El tercer aviso menor es este texto',
        problem: 'Falta tilde en la palabra',
      }),
    ]);

    expect(result.map((item) => item.problem)).toEqual([
      'Aviso bloqueante',
      'Aviso de formato en el encabezado',
      'Falta tilde en la palabra',
    ]);
  });

  it('lleva el since más bajo del grupo sin usarlo en la clave', () => {
    const sinSince = finding();
    const sinceOne = finding({ since: 1 });
    const sinceThree = finding({ since: 3 });
    expect(findingKey(sinceThree)).toBe(findingKey(sinSince));
    expect(findingKey(sinceThree)).toBe(findingKey(sinceOne));

    const result = groupFindings([
      sourced('a:', 'Comprensión', { since: 4 }),
      sourced('b:', 'Diseño', { since: 2, blocking: true }),
      sourced('c:', 'Preparación'),
    ]);
    expect(result).toHaveLength(1);
    expect(result[0].since).toBe(2);

    const withOneSince = groupFindings([
      sourced('a:', 'Comprensión'),
      sourced('b:', 'Diseño', { since: 3 }),
    ]);
    expect(withOneSince).toHaveLength(1);
    expect(withOneSince[0].since).toBe(3);

    const withoutSince = groupFindings([
      sourced('a:', 'Comprensión'),
      sourced('b:', 'Diseño'),
    ]);
    expect(withoutSince).toHaveLength(1);
    expect(withoutSince[0].since).toBeUndefined();
  });

  it('conserva una clave estable para agrupados y sueltos', () => {
    const first = withSource(
      finding({
        quote: 'El envío es gratis a partir de 50 €',
        problem: 'El requisito fija 50 € pero el código usa 40 €',
      }),
      'design:\u0000\u0000\u00001\u00000',
    );
    const loose = withSource(
      finding({
        quote: 'Otra cita distinta sobre la facturación',
        problem: 'Se duplica el IVA en las facturas',
      }),
      'diff:\u0000\u0000\u00001\u00000',
    );
    const entries: SourcedFinding[] = [
      { sourceId: 'design:', reviewer: 'Diseño', finding: first },
      {
        sourceId: 'comprehension:',
        reviewer: 'Comprensión',
        finding: finding({
          quote: 'El envío es gratis a partir de 50 €',
          problem: 'El requisito fija 50 € pero el código usa 40 €',
        }),
      },
      { sourceId: 'diff:', reviewer: 'Diff', finding: loose },
    ];

    const one = groupFindings(entries);
    const two = groupFindings(entries);
    expect(one.map((item) => findingKey(item))).toEqual(
      two.map((item) => findingKey(item)),
    );
    expect(new Set(one.map((item) => findingKey(item))).size).toBe(2);
  });

  it('devuelve las parejas de todos los miembros con su texto original, también si se repiten', () => {
    const quote = 'El envío es gratis a partir de 50 €';
    const problem = 'El requisito fija 50 € pero el código usa 40 €';
    const result = groupFindings([
      sourced('a:', 'Comprensión', {
        quote,
        problem,
        suggestion: 'Usa la constante',
      }),
      sourced('b:', 'Diseño', {
        quote,
        problem,
        suggestion: '',
      }),
      sourced('c:', 'Preparación', {
        quote: 'When el envío es gratis a partir de 50 €',
        problem,
        suggestion: '',
      }),
    ]);

    expect(result).toHaveLength(1);
    expect(findingRefs(result[0])).toEqual([
      { quote, problem },
      { quote, problem },
      {
        quote: 'When el envío es gratis a partir de 50 €',
        problem,
      },
    ]);
  });
});
