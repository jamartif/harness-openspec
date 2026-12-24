const formatoEuros = new Intl.NumberFormat('es-ES', {
  style: 'currency',
  currency: 'EUR',
});

export function formatearEuros(centimos) {
  return formatoEuros.format(centimos / 100);
}
