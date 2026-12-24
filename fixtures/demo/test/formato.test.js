import test from 'node:test';
import assert from 'node:assert/strict';

import { formatearEuros } from '../src/formato.js';

test('formatearEuros presenta los céntimos en formato español con euros', () => {
  assert.equal(formatearEuros(0), '0,00\u00a0€');
  assert.equal(formatearEuros(1234), '12,34\u00a0€');
  assert.equal(formatearEuros(1234567), '12.345,67\u00a0€');
});

test('formatearEuros presenta los importes negativos', () => {
  assert.equal(formatearEuros(-1234), '-12,34\u00a0€');
});
