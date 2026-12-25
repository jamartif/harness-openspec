const escapeRegExp = (text: string) =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/**
 * Si el texto nombra la rama, sola o dentro de una dirección web.
 *
 * Un nombre de una sola palabra, como «dev», solo cuenta detrás de «rama» o
 * «branch»: suelto puede ser cualquier otra cosa.
 */
function mentions(text: string, branch: string): boolean {
  const name = escapeRegExp(branch);
  const end = '(?![\\p{L}\\p{N}_/-]|\\.[\\p{L}\\p{N}])';
  const quote = '[«"\'`]?';
  const start = /^\p{L}+$/u.test(branch)
    ? `(?:(?:rama|branch)\\s+${quote}|/tree/)`
    : '(?<![\\p{L}\\p{N}_.-])';
  return new RegExp(`${start}${name}${end}`, 'iu').test(text);
}

/** La rama que nombra la petición cuando no es la elegida; si no, `null`. */
export function otherBranchMentioned(
  text: string,
  branches: string[],
  chosen: string,
): string | null {
  if (mentions(text, chosen)) return null;
  return (
    branches.find((branch) => branch !== chosen && mentions(text, branch)) ??
    null
  );
}
