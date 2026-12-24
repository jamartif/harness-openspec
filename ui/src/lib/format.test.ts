import { describe, expect, it } from 'vitest';
import { cost, duration, relativeTime } from './format';

describe('relativeTime', () => {
  it('usa el momento, los minutos y las horas del mismo día', () => {
    const now = new Date(2026, 11, 24, 12, 0, 0);
    const before = (seconds: number) =>
      new Date(now.getTime() - seconds * 1000).toISOString();

    expect(relativeTime(before(30), now)).toBe('hace un momento');
    expect(relativeTime(before(60), now)).toBe('hace 1 minuto');
    expect(relativeTime(before(9 * 60), now)).toBe('hace 9 minutos');
    expect(relativeTime(before(2 * 3600), now)).toBe('hace 2 horas');
  });

  it('cuenta días por el calendario local, no por bloques de 24 horas', () => {
    const now = new Date(2026, 11, 24, 0, 10, 0);
    const lateYesterday = new Date(2026, 11, 23, 23, 50, 0);
    expect(relativeTime(lateYesterday.toISOString(), now)).toBe('ayer');

    const earlyToday = new Date(2026, 11, 24, 0, 0, 0);
    const almostDayBefore = new Date(2026, 11, 22, 23, 59, 0);
    expect(relativeTime(almostDayBefore.toISOString(), earlyToday)).toBe(
      'el martes',
    );

    const twoDaysBefore = new Date(2026, 11, 22, 10, 0, 0);
    const sixDaysBefore = new Date(2026, 11, 18, 10, 0, 0);
    const sevenDaysBefore = new Date(2026, 11, 17, 10, 0, 0);
    const nowMidday = new Date(2026, 11, 24, 12, 0, 0);
    expect(relativeTime(twoDaysBefore.toISOString(), nowMidday)).toBe(
      'el martes',
    );
    expect(relativeTime(sixDaysBefore.toISOString(), nowMidday)).toBe(
      'el viernes',
    );
    expect(relativeTime(sevenDaysBefore.toISOString(), nowMidday)).toBe(
      'el 17 de diciembre',
    );
  });

  it('formatea fechas antiguas con mes o con año', () => {
    const now = new Date(2026, 11, 24, 12, 0, 0);
    const november = new Date(2026, 10, 3, 23, 30, 0);
    expect(relativeTime(november.toISOString(), now)).toBe(
      'el 3 de noviembre',
    );
    const otherYear = new Date(2025, 10, 3, 10, 0, 0);
    expect(relativeTime(otherYear.toISOString(), now)).toBe(
      'el 3 de noviembre de 2025',
    );
  });

  it('devuelve cadena vacía con una fecha ilegible', () => {
    expect(relativeTime('no es una fecha', new Date())).toBe('');
    expect(relativeTime('', new Date())).toBe('');
  });
});

describe('duration', () => {
  it('formatea milisegundos, segundos, minutos y horas', () => {
    expect(duration(850)).toBe('850 ms');
    expect(duration(12_000)).toBe('12 s');
    expect(duration(252_000)).toBe('4 min 12 s');
    expect(duration(240_000)).toBe('4 min');
    expect(duration(3_900_000)).toBe('1 h 5 min');
    expect(duration(3_600_000)).toBe('1 h');
  });
});

describe('cost', () => {
  it('usa coma decimal y cuatro decimales por debajo de un céntimo', () => {
    expect(cost(0.42)).toBe('0,42 USD');
    expect(cost(0.004)).toBe('0,0040 USD');
    expect(cost(1)).toBe('1,00 USD');
    expect(cost(0)).toBe('0,00 USD');
  });

  it('muestra desconocido si no hay coste', () => {
    expect(cost(null)).toBe('desconocido');
    expect(cost(undefined)).toBe('desconocido');
  });
});
