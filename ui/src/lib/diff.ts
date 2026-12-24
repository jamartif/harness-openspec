export type DiffLineKind =
  | 'header'
  | 'meta'
  | 'hunk'
  | 'add'
  | 'del'
  | 'context'
  | 'noNewline'
  | 'binary'
  | 'raw';

export type DiffLine = {
  kind: DiffLineKind;
  /** Contenido de la línea sin el salto de línea (sin `\n` ni `\r`). */
  text: string;
  /** Salto de línea original: `\n`, `\r\n` o vacío en la última línea. */
  eol: string;
};

export type DiffFile = {
  oldPath: string | null;
  newPath: string | null;
  /** Ruta que se enseña: la nueva si existe y, si no, la anterior. */
  path: string;
  oldMode: string | null;
  newMode: string | null;
  added: boolean;
  deleted: boolean;
  renamed: boolean;
  modeChanged: boolean;
  binary: boolean;
  isSpec: boolean;
  /** Líneas de contenido del bloque (sin cabeceras ni marcas de hunk). */
  lineCount: number;
  addedLines: number;
  removedLines: number;
  lines: DiffLine[];
};

export type ParsedDiff = {
  preamble: DiffLine[];
  files: DiffFile[];
};

type RawLine = {
  text: string;
  eol: string;
};

type RawDiffLine = DiffLine & { eol: string };

function splitPatchLines(patch: string): RawLine[] {
  const lines: RawLine[] = [];
  let index = 0;
  while (index < patch.length) {
    const newline = patch.indexOf('\n', index);
    if (newline === -1) {
      const rest = patch.slice(index);
      if (rest.endsWith('\r')) {
        lines.push({ text: rest.slice(0, -1), eol: '\r' });
      } else {
        lines.push({ text: rest, eol: '' });
      }
      break;
    }
    const hasCarriageReturn =
      newline > index && patch[newline - 1] === '\r';
    lines.push({
      text: patch.slice(index, hasCarriageReturn ? newline - 1 : newline),
      eol: hasCarriageReturn ? '\r\n' : '\n',
    });
    index = newline + 1;
  }
  return lines;
}

function decodeBytes(bytes: number[]): string {
  if (bytes.length === 0) return '';
  try {
    return new TextDecoder('utf-8', { fatal: false }).decode(
      new Uint8Array(bytes),
    );
  } catch {
    return bytes.map((byte) => String.fromCharCode(byte)).join('');
  }
}

/** Deshace una ruta entrecominada por git, incluidas escapes octales UTF-8. */
export function unquoteGitQuoted(
  input: string,
): { value: string; end: number } | null {
  if (!input.startsWith('"')) return null;
  const parts: string[] = [];
  const bytes: number[] = [];
  const flushBytes = () => {
    if (bytes.length === 0) return;
    parts.push(decodeBytes(bytes));
    bytes.length = 0;
  };
  let index = 1;
  while (index < input.length) {
    const char = input[index];
    if (char === '"') {
      flushBytes();
      return { value: parts.join(''), end: index + 1 };
    }
    if (char === '\\') {
      index += 1;
      if (index >= input.length) {
        flushBytes();
        parts.push('\\');
        break;
      }
      const escaped = input[index];
      if (escaped >= '0' && escaped <= '7') {
        let octal = escaped;
        let count = 1;
        while (
          count < 3 &&
          index + 1 < input.length &&
          input[index + 1] >= '0' &&
          input[index + 1] <= '7'
        ) {
          index += 1;
          octal += input[index];
          count += 1;
        }
        bytes.push(parseInt(octal, 8) & 0xff);
        index += 1;
        continue;
      }
      flushBytes();
      switch (escaped) {
        case 'a':
          parts.push('\x07');
          break;
        case 'b':
          parts.push('\b');
          break;
        case 'f':
          parts.push('\f');
          break;
        case 'n':
          parts.push('\n');
          break;
        case 'r':
          parts.push('\r');
          break;
        case 't':
          parts.push('\t');
          break;
        case 'v':
          parts.push('\v');
          break;
        case '\\':
          parts.push('\\');
          break;
        case '"':
          parts.push('"');
          break;
        default:
          parts.push(escaped);
          break;
      }
      index += 1;
      continue;
    }
    flushBytes();
    parts.push(char);
    index += 1;
  }
  flushBytes();
  return { value: parts.join(''), end: input.length };
}

function parsePathField(text: string): string {
  if (text.startsWith('"')) {
    const parsed = unquoteGitQuoted(text);
    if (parsed) return parsed.value;
  }
  return text;
}

function stripDiffPrefix(path: string, prefix: 'a/' | 'b/'): string {
  return path.startsWith(prefix) ? path.slice(prefix.length) : path;
}

function parseDiffGitPaths(line: string): {
  oldPath: string | null;
  newPath: string | null;
} {
  const content = line.slice('diff --git '.length);
  if (content.startsWith('"')) {
    const first = unquoteGitQuoted(content);
    if (first) {
      const rest = content.slice(first.end).replace(/^\s+/, '');
      const second = rest.startsWith('"')
        ? unquoteGitQuoted(rest)?.value ?? rest
        : rest;
      return {
        oldPath: stripDiffPrefix(first.value, 'a/'),
        newPath: stripDiffPrefix(second, 'b/'),
      };
    }
  }
  let fallback: { oldPath: string; newPath: string } | null = null;
  let position = content.indexOf(' b/', 1);
  while (position !== -1) {
    const oldPart = content.slice(0, position);
    const newPart = content.slice(position + 1);
    if (oldPart.startsWith('a/') && newPart.startsWith('b/')) {
      const oldPath = oldPart.slice(2);
      const newPath = newPart.slice(2);
      if (!fallback) fallback = { oldPath, newPath };
      if (oldPath === newPath) return { oldPath, newPath };
    }
    position = content.indexOf(' b/', position + 1);
  }
  if (fallback) return fallback;
  return { oldPath: null, newPath: null };
}

function parseMarkerPath(
  rest: string,
  prefix: 'a/' | 'b/',
): string | null {
  let value: string;
  if (rest.startsWith('"')) {
    const parsed = unquoteGitQuoted(rest);
    value = parsed ? parsed.value : rest;
  } else {
    const tab = rest.indexOf('\t');
    value = tab === -1 ? rest : rest.slice(0, tab);
  }
  if (value === '/dev/null') return null;
  return stripDiffPrefix(value, prefix);
}

type BuildFile = {
  lines: RawDiffLine[];
  fallbackOldPath: string | null;
  fallbackNewPath: string | null;
  oldMarkerPath: string | null;
  newMarkerPath: string | null;
  sawOldMarker: boolean;
  sawNewMarker: boolean;
  renameFrom: string | null;
  renameTo: string | null;
  oldMode: string | null;
  newMode: string | null;
  added: boolean;
  deleted: boolean;
  renamed: boolean;
  binary: boolean;
};

function lineOf(kind: DiffLineKind, raw: RawLine): RawDiffLine {
  return { kind, text: raw.text, eol: raw.eol };
}

function isSpecPath(path: string | null | undefined): boolean {
  return (
    typeof path === 'string' &&
    (path === 'openspec' || path.startsWith('openspec/'))
  );
}

function finalizeFile(build: BuildFile): DiffFile {
  let oldPath: string | null;
  let newPath: string | null;

  if (build.renamed && (build.renameFrom !== null || build.renameTo !== null)) {
    oldPath = build.renameFrom ?? build.fallbackOldPath;
    newPath = build.renameTo ?? build.fallbackNewPath;
  } else if (build.added) {
    oldPath = null;
    newPath =
      build.newMarkerPath ??
      build.fallbackNewPath ??
      build.fallbackOldPath ??
      null;
  } else if (build.deleted) {
    oldPath =
      build.oldMarkerPath ??
      build.fallbackOldPath ??
      build.fallbackNewPath ??
      null;
    newPath = null;
  } else if (build.sawOldMarker || build.sawNewMarker) {
    oldPath =
      build.sawOldMarker ? build.oldMarkerPath : build.fallbackOldPath;
    newPath =
      build.sawNewMarker ? build.newMarkerPath : build.fallbackNewPath;
  } else {
    oldPath = build.fallbackOldPath;
    newPath = build.fallbackNewPath;
  }

  const renamed =
    build.renamed ||
    (oldPath !== null && newPath !== null && oldPath !== newPath);
  const path = newPath ?? oldPath ?? '(sin ruta)';
  const modeChanged =
    build.oldMode !== null &&
    build.newMode !== null &&
    build.oldMode !== build.newMode;

  const contentKinds = new Set<DiffLineKind>([
    'add',
    'del',
    'context',
    'raw',
    'noNewline',
  ]);
  const lineCount = build.lines.filter((line) =>
    contentKinds.has(line.kind),
  ).length;
  const addedLines = build.lines.filter((line) => line.kind === 'add').length;
  const removedLines = build.lines.filter((line) => line.kind === 'del').length;

  return {
    oldPath,
    newPath,
    path,
    oldMode: build.oldMode,
    newMode: build.newMode,
    added: build.added,
    deleted: build.deleted,
    renamed,
    modeChanged,
    binary: build.binary,
    isSpec: isSpecPath(oldPath) || isSpecPath(newPath),
    lineCount,
    addedLines,
    removedLines,
    lines: build.lines,
  };
}

export function parseDiff(patch: string): ParsedDiff {
  if (patch === '') return { preamble: [], files: [] };
  const rawLines = splitPatchLines(patch);
  const preamble: DiffLine[] = [];
  const files: DiffFile[] = [];
  let build: BuildFile | null = null;
  let inHunk = false;
  let oldRemaining = 0;
  let newRemaining = 0;
  let binaryBlock = false;

  const startFile = (raw: RawLine): BuildFile => {
    const paths = parseDiffGitPaths(raw.text);
    return {
      lines: [lineOf('header', raw)],
      fallbackOldPath: paths.oldPath,
      fallbackNewPath: paths.newPath,
      oldMarkerPath: null,
      newMarkerPath: null,
      sawOldMarker: false,
      sawNewMarker: false,
      renameFrom: null,
      renameTo: null,
      oldMode: null,
      newMode: null,
      added: false,
      deleted: false,
      renamed: false,
      binary: false,
    };
  };

  const pushRaw = (raw: RawLine, kind: DiffLineKind = 'raw') => {
    const target = build ? build.lines : preamble;
    target.push(lineOf(kind, raw));
  };

  for (const raw of rawLines) {
    if (raw.text.startsWith('diff --git ')) {
      if (build) files.push(finalizeFile(build));
      build = startFile(raw);
      inHunk = false;
      oldRemaining = 0;
      newRemaining = 0;
      binaryBlock = false;
      continue;
    }

    if (!build) {
      preamble.push(lineOf('raw', raw));
      continue;
    }

    if (inHunk) {
      const text = raw.text;
      if (text.startsWith('+')) {
        build.lines.push(lineOf('add', raw));
        newRemaining -= 1;
      } else if (text.startsWith('-')) {
        build.lines.push(lineOf('del', raw));
        oldRemaining -= 1;
      } else if (text.startsWith(' ')) {
        build.lines.push(lineOf('context', raw));
        oldRemaining -= 1;
        newRemaining -= 1;
      } else if (text.startsWith('\\')) {
        build.lines.push(lineOf('noNewline', raw));
      } else if (text === '') {
        build.lines.push(lineOf('context', raw));
        oldRemaining -= 1;
        newRemaining -= 1;
      } else {
        pushRaw(raw);
      }
      if (oldRemaining <= 0 && newRemaining <= 0) {
        oldRemaining = 0;
        newRemaining = 0;
        inHunk = false;
      }
      continue;
    }

    if (binaryBlock) {
      build.lines.push(lineOf('raw', raw));
      continue;
    }

    const text = raw.text;
    if (text.startsWith('@@ ')) {
      const match = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(text);
      if (match) {
        oldRemaining = match[2] === undefined ? 1 : Number(match[2]);
        newRemaining = match[4] === undefined ? 1 : Number(match[4]);
        build.lines.push(lineOf('hunk', raw));
        if (oldRemaining > 0 || newRemaining > 0) {
          inHunk = true;
        }
      } else {
        pushRaw(raw);
      }
      continue;
    }

    if (text.startsWith('old mode ')) {
      build.oldMode = text.slice('old mode '.length).trim();
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('new mode ')) {
      build.newMode = text.slice('new mode '.length).trim();
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('deleted file mode ')) {
      build.deleted = true;
      build.oldMode = text.slice('deleted file mode '.length).trim();
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('new file mode ')) {
      build.added = true;
      build.newMode = text.slice('new file mode '.length).trim();
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('rename from ')) {
      build.renamed = true;
      build.renameFrom = parsePathField(text.slice('rename from '.length));
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('rename to ')) {
      build.renamed = true;
      build.renameTo = parsePathField(text.slice('rename to '.length));
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('copy from ')) {
      build.renamed = true;
      build.renameFrom = parsePathField(text.slice('copy from '.length));
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text.startsWith('copy to ')) {
      build.renamed = true;
      build.renameTo = parsePathField(text.slice('copy to '.length));
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (
      text.startsWith('similarity index ') ||
      text.startsWith('dissimilarity index ') ||
      text.startsWith('index ')
    ) {
      build.lines.push(lineOf('meta', raw));
      continue;
    }
    if (text === 'GIT binary patch') {
      build.binary = true;
      binaryBlock = true;
      build.lines.push(lineOf('binary', raw));
      continue;
    }
    if (
      text.startsWith('Binary files ') &&
      text.endsWith(' differ')
    ) {
      build.binary = true;
      build.lines.push(lineOf('binary', raw));
      continue;
    }
    if (text.startsWith('--- ')) {
      const rest = text.slice('--- '.length);
      build.sawOldMarker = true;
      build.oldMarkerPath = parseMarkerPath(rest, 'a/');
      build.lines.push(lineOf('header', raw));
      continue;
    }
    if (text.startsWith('+++ ')) {
      const rest = text.slice('+++ '.length);
      build.sawNewMarker = true;
      build.newMarkerPath = parseMarkerPath(rest, 'b/');
      build.lines.push(lineOf('header', raw));
      continue;
    }
    if (text.startsWith('\\')) {
      build.lines.push(lineOf('noNewline', raw));
      continue;
    }

    pushRaw(raw);
  }

  if (build) files.push(finalizeFile(build));

  return { preamble, files };
}

export function reconstructPatch(parsed: ParsedDiff): string {
  const all: Array<DiffLine> = [
    ...parsed.preamble,
    ...parsed.files.flatMap((file) => file.lines),
  ];
  return all.map((line) => line.text + line.eol).join('');
}

export function orderDiffFiles(files: DiffFile[]): DiffFile[] {
  return [...files.filter((file) => !file.isSpec), ...files.filter((file) => file.isSpec)];
}

export type DiffFileStats = {
  addedLines: number;
  removedLines: number;
};

/** Estadísticas de líneas de cada archivo, indexadas por todas sus rutas. */
export function diffFileStatsByPath(
  files: DiffFile[],
): Map<string, DiffFileStats> {
  const stats = new Map<string, DiffFileStats>();
  for (const file of files) {
    const value = {
      addedLines: file.addedLines,
      removedLines: file.removedLines,
    };
    for (const path of [file.path, file.newPath, file.oldPath]) {
      if (typeof path === 'string' && path !== '') {
        stats.set(path, value);
      }
    }
  }
  return stats;
}

export type LineDiffKind = 'same' | 'add' | 'del';

export type LineDiffEntry = {
  kind: LineDiffKind;
  text: string;
};

function splitSpecLines(text: string): string[] {
  if (text === '') return [];
  const lines = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');
  if (lines.length > 0 && lines[lines.length - 1] === '') {
    lines.pop();
  }
  return lines;
}

/**
 * Subsecuencia común más larga por líneas, sin dependencias.
 * Las líneas en blanco se conservan en la salida, pero quien cuenta
 * líneas quitadas o añadidas no debe contarlas.
 */
export function lineDiff(before: string, after: string): LineDiffEntry[] {
  const beforeLines = splitSpecLines(before);
  const afterLines = splitSpecLines(after);
  const rows = beforeLines.length;
  const columns = afterLines.length;
  const lcs: number[][] = Array.from({ length: rows + 1 }, () =>
    new Array<number>(columns + 1).fill(0),
  );

  for (let row = rows - 1; row >= 0; row -= 1) {
    for (let column = columns - 1; column >= 0; column -= 1) {
      lcs[row][column] =
        beforeLines[row] === afterLines[column]
          ? lcs[row + 1][column + 1] + 1
          : Math.max(lcs[row + 1][column], lcs[row][column + 1]);
    }
  }

  const result: LineDiffEntry[] = [];
  let row = 0;
  let column = 0;
  while (row < rows && column < columns) {
    if (beforeLines[row] === afterLines[column]) {
      result.push({ kind: 'same', text: beforeLines[row] });
      row += 1;
      column += 1;
    } else if (lcs[row + 1][column] >= lcs[row][column + 1]) {
      result.push({ kind: 'del', text: beforeLines[row] });
      row += 1;
    } else {
      result.push({ kind: 'add', text: afterLines[column] });
      column += 1;
    }
  }
  while (row < rows) {
    result.push({ kind: 'del', text: beforeLines[row] });
    row += 1;
  }
  while (column < columns) {
    result.push({ kind: 'add', text: afterLines[column] });
    column += 1;
  }
  return result;
}

export { isSpecPath };
