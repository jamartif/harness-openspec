export function subtotal(lineas) {
  if (!Array.isArray(lineas)) {
    throw new TypeError('Las líneas deben ser un array');
  }

  let total = 0;
  for (const linea of lineas) {
    if (linea === null || typeof linea !== 'object') {
      throw new TypeError('Cada línea debe ser un objeto');
    }

    const { precioCentimos, cantidad } = linea;
    if (!Number.isInteger(precioCentimos) || precioCentimos < 0) {
      throw new TypeError('precioCentimos debe ser un entero no negativo');
    }
    if (!Number.isInteger(cantidad) || cantidad < 0) {
      throw new TypeError('cantidad debe ser un entero no negativo');
    }

    total += precioCentimos * cantidad;
  }

  return total;
}

export function aplicarDescuento(centimos, porcentaje) {
  return Math.round((centimos * (100 - porcentaje)) / 100);
}

export function total(lineas, { descuento = 0, envioCentimos = 495 } = {}) {
  const base = subtotal(lineas);
  if (lineas.length === 0) {
    return 0;
  }

  return aplicarDescuento(base, descuento) + envioCentimos;
}
