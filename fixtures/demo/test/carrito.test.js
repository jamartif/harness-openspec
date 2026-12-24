import test from 'node:test';
import assert from 'node:assert/strict';

import { aplicarDescuento, subtotal, total } from '../src/carrito.js';

test('subtotal suma precio por cantidad de todas las líneas', () => {
  const lineas = [
    { precioCentimos: 1250, cantidad: 2 },
    { precioCentimos: 399, cantidad: 1 },
  ];

  assert.equal(subtotal(lineas), 2899);
});

test('subtotal de un carrito vacío es cero', () => {
  assert.equal(subtotal([]), 0);
});

test('subtotal rechaza líneas con importes o cantidades inválidas', () => {
  assert.throws(() => subtotal('no es un array'), TypeError);
  assert.throws(() => subtotal([null]), TypeError);
  assert.throws(() => subtotal([{ precioCentimos: -1, cantidad: 1 }]), TypeError);
  assert.throws(() => subtotal([{ precioCentimos: 1.5, cantidad: 1 }]), TypeError);
  assert.throws(() => subtotal([{ precioCentimos: 100, cantidad: -2 }]), TypeError);
  assert.throws(() => subtotal([{ precioCentimos: 100, cantidad: 0.5 }]), TypeError);
  assert.throws(() => subtotal([{ precioCentimos: '100', cantidad: 1 }]), TypeError);
});

test('aplicarDescuento aplica el porcentaje redondeando al céntimo', () => {
  assert.equal(aplicarDescuento(1000, 10), 900);
  assert.equal(aplicarDescuento(999, 10), 899);
});

test('aplicarDescuento admite el 0 % y el 100 %', () => {
  assert.equal(aplicarDescuento(1000, 0), 1000);
  assert.equal(aplicarDescuento(1000, 100), 0);
});

test('total añade el envío por defecto de 4,95 €', () => {
  const lineas = [{ precioCentimos: 1000, cantidad: 1 }];

  assert.equal(total(lineas), 1495);
});

test('total admite un envío personalizado', () => {
  const lineas = [{ precioCentimos: 1000, cantidad: 1 }];

  assert.equal(total(lineas, { envioCentimos: 0 }), 1000);
  assert.equal(total(lineas, { envioCentimos: 250 }), 1250);
});

test('total aplica el descuento antes del envío', () => {
  const lineas = [{ precioCentimos: 1000, cantidad: 1 }];

  assert.equal(total(lineas, { descuento: 10 }), 1395);
});

test('total con descuentos del 0 % y del 100 %', () => {
  const lineas = [{ precioCentimos: 2000, cantidad: 1 }];

  assert.equal(total(lineas, { descuento: 0 }), 2495);
  assert.equal(total(lineas, { descuento: 100 }), 495);
});

test('total de un carrito vacío no cobra envío', () => {
  assert.equal(total([]), 0);
  assert.equal(total([], { descuento: 10, envioCentimos: 495 }), 0);
});
