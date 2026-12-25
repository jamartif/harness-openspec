const OPERATOR_CHARS = ['|', ';', '&', '$', '`', '>', '<'];

function hasOperator(word: string): boolean {
  return OPERATOR_CHARS.some((char) => word.includes(char));
}

function parseCommand(
  command: string,
): { prefix: string[]; words: string[] } | null {
  const trimmed = command.trim();
  if (trimmed === '') return null;
  const tokens = trimmed.split(/\s+/);
  let prefix: string[] = [];
  let words = tokens;
  if (tokens[0] === 'cd') {
    if (tokens.length < 4 || tokens[2] !== '&&') return null;
    if (hasOperator(tokens[1])) return null;
    prefix = tokens.slice(0, 3);
    words = tokens.slice(3);
  }
  if (words.length === 0 || words.some(hasOperator)) return null;
  return { prefix, words };
}

type Formatter = {
  head: number;
  flags: string[];
  replacement: string | null;
  trailing?: string;
};

function matchFormatter(words: string[]): Formatter | null {
  const starts = (expected: string[]) =>
    expected.every((word, index) => words[index] === word);

  if (starts(['cargo', 'fmt'])) {
    return { head: 2, flags: ['--check'], replacement: null, trailing: '--' };
  }
  if (starts(['black'])) {
    return { head: 1, flags: ['--check'], replacement: null };
  }
  if (starts(['ruff', 'format'])) {
    return { head: 2, flags: ['--check'], replacement: null };
  }
  if (starts(['dart', 'format'])) {
    return {
      head: 2,
      flags: ['--set-exit-if-changed'],
      replacement: null,
    };
  }
  if (starts(['terraform', 'fmt'])) {
    return { head: 2, flags: ['-check'], replacement: null };
  }
  for (const head of [
    ['prettier'],
    ['npx', 'prettier'],
    ['pnpm', 'exec', 'prettier'],
    ['yarn', 'prettier'],
    ['bunx', 'prettier'],
  ]) {
    if (starts(head)) {
      return {
        head: head.length,
        flags: ['--check', '-c'],
        replacement: '--write',
      };
    }
  }
  return null;
}

function changeFlags(
  args: string[],
  flags: string[],
  replacement: string | null,
): string[] | null {
  let changed = false;
  const next: string[] = [];
  for (const word of args) {
    if (!flags.includes(word)) {
      next.push(word);
      continue;
    }
    if (!changed) {
      changed = true;
      if (replacement !== null) next.push(replacement);
    }
  }
  return changed ? next : null;
}

export function knownFix(command: string): string | null {
  const parsed = parseCommand(command);
  if (!parsed) return null;
  const formatter = matchFormatter(parsed.words);
  if (!formatter) return null;
  const head = parsed.words.slice(0, formatter.head);
  const args = parsed.words.slice(formatter.head);
  let changed = changeFlags(args, formatter.flags, formatter.replacement);
  if (!changed) return null;
  if (formatter.trailing !== undefined) {
    while (
      changed.length > 0 &&
      changed[changed.length - 1] === formatter.trailing
    ) {
      changed = changed.slice(0, -1);
    }
  }
  return [...parsed.prefix, ...head, ...changed].join(' ');
}
