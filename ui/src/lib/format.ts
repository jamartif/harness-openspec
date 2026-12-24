const MONTHS = [
  'enero',
  'febrero',
  'marzo',
  'abril',
  'mayo',
  'junio',
  'julio',
  'agosto',
  'septiembre',
  'octubre',
  'noviembre',
  'diciembre',
] as const;

const WEEKDAYS = [
  'domingo',
  'lunes',
  'martes',
  'miércoles',
  'jueves',
  'viernes',
  'sábado',
] as const;

const DAY_MS = 86_400_000;

function localDayNumber(date: Date): number {
  return Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / DAY_MS;
}

export function relativeTime(
  iso: string,
  now: Date | number | string = new Date(),
): string {
  const then = new Date(iso);
  const current = now instanceof Date ? now : new Date(now);
  if (
    Number.isNaN(then.getTime()) ||
    Number.isNaN(current.getTime())
  ) {
    return '';
  }

  const dayDiff = Math.round(localDayNumber(current) - localDayNumber(then));

  if (dayDiff <= 0) {
    const diffMs = current.getTime() - then.getTime();
    if (diffMs < 60_000) return 'hace un momento';
    const minutes = Math.floor(diffMs / 60_000);
    if (minutes < 60) {
      return `hace ${minutes} ${minutes === 1 ? 'minuto' : 'minutos'}`;
    }
    const hours = Math.floor(minutes / 60);
    return `hace ${hours} ${hours === 1 ? 'hora' : 'horas'}`;
  }

  if (dayDiff === 1) return 'ayer';

  if (dayDiff <= 6) {
    return `el ${WEEKDAYS[then.getDay()]}`;
  }

  const day = then.getDate();
  const month = MONTHS[then.getMonth()];
  if (then.getFullYear() !== current.getFullYear()) {
    return `el ${day} de ${month} de ${then.getFullYear()}`;
  }
  return `el ${day} de ${month}`;
}

export function duration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return '';
  if (ms < 1000) return `${Math.round(ms)} ms`;

  const totalSeconds = Math.floor(ms / 1000);
  if (totalSeconds < 60) return `${totalSeconds} s`;

  const totalMinutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  if (totalMinutes < 60) {
    if (seconds === 0) return `${totalMinutes} min`;
    return `${totalMinutes} min ${seconds} s`;
  }

  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (minutes === 0) return `${hours} h`;
  return `${hours} h ${minutes} min`;
}

export function cost(usd: number | null | undefined): string {
  if (usd === null || usd === undefined || !Number.isFinite(usd)) {
    return 'desconocido';
  }
  const decimals = usd !== 0 && Math.abs(usd) < 0.01 ? 4 : 2;
  const [whole, fraction] = usd.toFixed(decimals).split('.');
  return `${whole.replace(/\B(?=(\d{3})+$)/g, '.')},${fraction} USD`;
}

// 'always' es de ES2023 y la configuración de TypeScript llega a ES2022.
const INTEGER = new Intl.NumberFormat('es', {
  maximumFractionDigits: 0,
  useGrouping: 'always',
} as unknown as Intl.NumberFormatOptions);

export function integer(value: number): string {
  return INTEGER.format(value);
}
