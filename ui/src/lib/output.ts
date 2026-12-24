const MAX_LINES = 6;

/** Líneas con las que los ejecutores de tests habituales nombran un fallo. */
const FAILURE =
  /^\s*(?:×|✗|✕|●|not ok\b|FAIL(?:ED)?\b|--- FAIL)|\bFAILED$|\bAssertionError\b/;
const PANIC = /\bpanicked at\b/;

/**
 * Las líneas que explican por qué falló una comprobación o, si no se
 * reconocen, las últimas de la salida.
 */
export function failureLines(output: string | null | undefined): string[] {
  const lines = (output ?? '')
    .replace(/\r\n?/g, '\n')
    .split('\n')
    .map((line) => line.trimEnd());
  const found: string[] = [];
  lines.forEach((line, index) => {
    if (PANIC.test(line)) {
      // El motivo de un pánico de Rust va en la línea siguiente.
      found.push(lines[index + 1]?.trim() || line.trim());
    } else if (FAILURE.test(line)) {
      found.push(line.trim());
    }
  });
  const unique = [...new Set(found)];
  if (unique.length > 0) return unique.slice(0, MAX_LINES);
  while (lines.length > 0 && lines[lines.length - 1].trim() === '') lines.pop();
  return lines.slice(-MAX_LINES);
}
