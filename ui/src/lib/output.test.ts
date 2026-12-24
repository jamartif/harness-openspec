import { describe, expect, it } from 'vitest';
import { failureLines } from './output';

describe('failureLines', () => {
  it('en cargo, deja los tests que fallan y su motivo', () => {
    const output = [
      'test bien ... ok',
      'test stage_all ... FAILED',
      "thread 'stage_all' panicked at tests/nested.rs:43:5:",
      'Err(PathEscapesRepository { path: "nested/" })',
      'test result: FAILED. 0 passed; 1 failed',
      '     Running tests/otro.rs',
      'error: test failed, to rerun pass `--test nested`',
    ].join('\n');
    expect(failureLines(output)).toEqual([
      'test stage_all ... FAILED',
      'Err(PathEscapesRepository { path: "nested/" })',
    ]);
  });

  it('en Vitest, deja el test y la aserción', () => {
    expect(
      failureLines(' ✓ a.test.ts\n   × suma 3ms\nAssertionError: expected 1 to be 2\n Tests 1 failed'),
    ).toEqual(['× suma 3ms', 'AssertionError: expected 1 to be 2']);
  });

  it('si no reconoce el fallo, muestra las seis últimas líneas', () => {
    const output = `${[1, 2, 3, 4, 5, 6, 7, 8].join('\r\n')}\r\n\r\n`;
    expect(failureLines(output)).toEqual(['3', '4', '5', '6', '7', '8']);
    expect(failureLines(null)).toEqual([]);
  });
});
