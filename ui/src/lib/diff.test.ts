import { describe, expect, it } from 'vitest';
import {
  diffFileStatsByPath,
  lineDiff,
  orderDiffFiles,
  parseDiff,
  reconstructPatch,
  unquoteGitQuoted,
} from './diff';

function expectRoundTrip(patch: string) {
  const parsed = parseDiff(patch);
  expect(reconstructPatch(parsed)).toBe(patch);
  return parsed;
}

describe('parseDiff', () => {
  it('separa un diff de varios archivos y cuenta líneas', () => {
    const patch = [
      'diff --git a/src/app.ts b/src/app.ts',
      'index 1111111..2222222 100644',
      '--- a/src/app.ts',
      '+++ b/src/app.ts',
      '@@ -1,2 +1,2 @@',
      ' uno',
      '-uno viejo',
      '+uno nuevo',
      'diff --git a/openspec/cambio.md b/openspec/cambio.md',
      '--- a/openspec/cambio.md',
      '+++ b/openspec/cambio.md',
      '@@ -1 +1 @@',
      '-viejo',
      '+nuevo',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files).toHaveLength(2);
    expect(parsed.files[0]).toMatchObject({
      oldPath: 'src/app.ts',
      newPath: 'src/app.ts',
      path: 'src/app.ts',
      added: false,
      deleted: false,
      renamed: false,
      binary: false,
      isSpec: false,
      lineCount: 3,
      addedLines: 1,
      removedLines: 1,
    });
    expect(parsed.files[0].lines.map((line) => line.kind)).toEqual([
      'header',
      'meta',
      'header',
      'header',
      'hunk',
      'context',
      'del',
      'add',
    ]);
    expect(parsed.files[1]).toMatchObject({
      path: 'openspec/cambio.md',
      isSpec: true,
      lineCount: 2,
      addedLines: 1,
      removedLines: 1,
    });
  });

  it('respeta los contadores del hunk aunque el contenido parezca una cabecera', () => {
    const patch = [
      'diff --git a/notas.txt b/notas.txt',
      '--- a/notas.txt',
      '+++ b/notas.txt',
      '@@ -1,4 +1,4 @@',
      ' linea',
      '--- contenido con guiones',
      '+++ contenido con más',
      ' diff --git a/falso b/falso',
      '-otra',
      '+otra nueva',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files).toHaveLength(1);
    const file = parsed.files[0];
    expect(file.path).toBe('notas.txt');
    expect(file.lines.map((line) => line.kind)).toEqual([
      'header',
      'header',
      'header',
      'hunk',
      'context',
      'del',
      'add',
      'context',
      'del',
      'add',
    ]);
    expect(file.lines[5].text).toBe('--- contenido con guiones');
    expect(file.lines[6].text).toBe('+++ contenido con más');
    expect(file.lines[7].text).toBe(' diff --git a/falso b/falso');
    expect(file.lines[8].text).toBe('-otra');
    expect(file.lines[9].text).toBe('+otra nueva');
  });

  it('lee rutas con espacios aunque la cabecera termine en tabulador', () => {
    const patch = [
      'diff --git a/con espacio.txt b/con espacio.txt',
      'index 1..2 100644',
      '--- a/con espacio.txt\t',
      '+++ b/con espacio.txt\t',
      '@@ -1 +1 @@',
      '-x',
      '+y',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0].oldPath).toBe('con espacio.txt');
    expect(parsed.files[0].newPath).toBe('con espacio.txt');
    expect(parsed.files[0].path).toBe('con espacio.txt');
  });

  it('lee rutas con ñ sin entrecomillar', () => {
    const patch = [
      'diff --git a/ñandú.txt b/ñandú.txt',
      '--- a/ñandú.txt',
      '+++ b/ñandú.txt',
      '@@ -1 +1 @@',
      '-x',
      '+y',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0].path).toBe('ñandú.txt');
  });

  it('deshace rutas entrecomilladas con escapes octales y \\t final', () => {
    const patch = [
      'diff --git "a/\\303\\261and\\303\\272.txt" "b/\\303\\261and\\303\\272.txt"',
      '--- "a/\\303\\261and\\303\\272.txt"',
      '+++ "b/\\303\\261and\\303\\272.txt"',
      '@@ -1 +1 @@',
      '-x',
      '+y',
      'diff --git "a/archivo \\042raro\\042\\tfinal" "b/archivo \\042raro\\042\\tfinal"',
      '--- "a/archivo \\042raro\\042\\tfinal"',
      '+++ "b/archivo \\042raro\\042\\tfinal"',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0].path).toBe('ñandú.txt');
    expect(parsed.files[1].path).toBe('archivo "raro"\tfinal');
    expect(unquoteGitQuoted('"a\\t\\"b\\""')).toEqual({
      value: 'a\t"b"',
      end: 10,
    });
  });

  it('reconoce un renombrado puro con espacios', () => {
    const patch = [
      'diff --git a/viejo nombre.txt b/nuevo nombre.txt',
      'similarity index 100%',
      'rename from viejo nombre.txt',
      'rename to nuevo nombre.txt',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files).toHaveLength(1);
    expect(parsed.files[0]).toMatchObject({
      oldPath: 'viejo nombre.txt',
      newPath: 'nuevo nombre.txt',
      path: 'nuevo nombre.txt',
      renamed: true,
      added: false,
      deleted: false,
      lineCount: 0,
    });
  });

  it('reconoce un cambio de permisos', () => {
    const patch = [
      'diff --git a/scripts/run.sh b/scripts/run.sh',
      'old mode 100644',
      'new mode 100755',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0]).toMatchObject({
      path: 'scripts/run.sh',
      oldMode: '100644',
      newMode: '100755',
      modeChanged: true,
      renamed: false,
    });
  });

  it('reconoce archivos nuevos y borrados vacíos', () => {
    const patch = [
      'diff --git a/vacio nuevo.txt b/vacio nuevo.txt',
      'new file mode 100644',
      'index 0000000..e69de29',
      'diff --git a/borrado.txt b/borrado.txt',
      'deleted file mode 100644',
      'index e69de29..0000000',
      '--- a/borrado.txt',
      '+++ /dev/null',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0]).toMatchObject({
      oldPath: null,
      newPath: 'vacio nuevo.txt',
      path: 'vacio nuevo.txt',
      added: true,
      deleted: false,
      newMode: '100644',
    });
    expect(parsed.files[1]).toMatchObject({
      oldPath: 'borrado.txt',
      newPath: null,
      path: 'borrado.txt',
      added: false,
      deleted: true,
      oldMode: '100644',
    });
  });

  it('reconoce binarios en sus dos formatos sin perder líneas', () => {
    const textual = [
      'diff --git a/img.bin b/img.bin',
      'index 111..222 100644',
      'Binary files a/img.bin and b/img.bin differ',
      '',
    ].join('\n');
    const parsedTextual = expectRoundTrip(textual);
    expect(parsedTextual.files[0].binary).toBe(true);
    expect(parsedTextual.files[0].lines.at(-1)?.kind).toBe('binary');

    const binaryPatch = [
      'diff --git a/img.bin b/img.bin',
      'new file mode 100644',
      'index 0000000..1111111',
      'GIT binary patch',
      'literal 5',
      'McmYew%wu2z00iFwJOBUy',
      '',
      'literal 5',
      'McmYew%wu2#00iCvI{*Lx',
      '',
      'diff --git a/otro.txt b/otro.txt',
      '--- a/otro.txt',
      '+++ b/otro.txt',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      '',
    ].join('\n');
    const parsedBinary = expectRoundTrip(binaryPatch);
    expect(parsedBinary.files).toHaveLength(2);
    expect(parsedBinary.files[0].binary).toBe(true);
    expect(parsedBinary.files[0].path).toBe('img.bin');
    expect(parsedBinary.files[1].path).toBe('otro.txt');
  });

  it('conserva «No newline at end of file» en ambos lados', () => {
    const patch = [
      'diff --git a/a.txt b/a.txt',
      '--- a/a.txt',
      '+++ b/a.txt',
      '@@ -1 +1 @@',
      '-viejo',
      '\\ No newline at end of file',
      '+nuevo',
      '\\ No newline at end of file',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    const kinds = parsed.files[0].lines.map((line) => line.kind);
    expect(kinds).toEqual([
      'header',
      'header',
      'header',
      'hunk',
      'del',
      'noNewline',
      'add',
      'noNewline',
    ]);
    expect(parsed.files[0].addedLines).toBe(1);
    expect(parsed.files[0].removedLines).toBe(1);
  });

  it('conserva saltos CRLF y los reconstruye igual', () => {
    const patch = [
      'diff --git a/a.txt b/a.txt',
      '--- a/a.txt',
      '+++ b/a.txt',
      '@@ -1 +1 @@',
      '-viejo',
      '+nuevo',
      '',
    ].join('\r\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.files[0].path).toBe('a.txt');
    expect(parsed.files[0].lines.every((line) => line.eol === '\r\n')).toBe(
      true,
    );
  });

  it('trata un patch vacío sin archivos', () => {
    expect(parseDiff('')).toEqual({ preamble: [], files: [] });
    expect(reconstructPatch(parseDiff(''))).toBe('');
  });

  it('muestra en crudo lo que no reconoce sin perder ninguna línea', () => {
    const patch = [
      'cabecera desconocida',
      'otra línea',
      'diff --git a/x.txt b/x.txt',
      '--- a/x.txt',
      '+++ b/x.txt',
      'línea desconocida',
      '@@ roto @@',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      'colofón raro',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(parsed.preamble.map((line) => line.text)).toEqual([
      'cabecera desconocida',
      'otra línea',
    ]);
    expect(parsed.files[0].lines.map((line) => line.text)).toContain(
      'línea desconocida',
    );
    expect(parsed.files[0].lines.map((line) => line.text)).toContain(
      '@@ roto @@',
    );
    expect(parsed.files[0].lines.map((line) => line.text)).toContain(
      'colofón raro',
    );
    expect(parsed.files[0].lines.at(-1)?.kind).toBe('raw');
  });

  it('indexa las líneas añadidas y eliminadas por todas las rutas del archivo', () => {
    const patch = [
      'diff --git a/viejo.ts b/nuevo.ts',
      'similarity index 90%',
      'rename from viejo.ts',
      'rename to nuevo.ts',
      '--- a/viejo.ts',
      '+++ b/nuevo.ts',
      '@@ -1,2 +1,3 @@',
      '-vieja',
      '+nueva',
      '+otra',
      ' línea',
      '',
    ].join('\n');
    const parsed = parseDiff(patch);
    const stats = diffFileStatsByPath(parsed.files);
    expect(stats.get('nuevo.ts')).toEqual({ addedLines: 2, removedLines: 1 });
    expect(stats.get('viejo.ts')).toEqual({ addedLines: 2, removedLines: 1 });
  });

  it('ordena código primero y openspec después', () => {
    const patch = [
      'diff --git a/openspec/a.md b/openspec/a.md',
      '--- a/openspec/a.md',
      '+++ b/openspec/a.md',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      'diff --git a/src/a.ts b/src/a.ts',
      '--- a/src/a.ts',
      '+++ b/src/a.ts',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      'diff --git a/openspec/z.md b/openspec/z.md',
      '--- a/openspec/z.md',
      '+++ b/openspec/z.md',
      '@@ -1 +1 @@',
      '-a',
      '+b',
      '',
    ].join('\n');

    const parsed = expectRoundTrip(patch);
    expect(orderDiffFiles(parsed.files).map((file) => file.path)).toEqual([
      'src/a.ts',
      'openspec/a.md',
      'openspec/z.md',
    ]);
  });
});

describe('lineDiff', () => {
  it('líneas iguales quedan sin marca', () => {
    expect(lineDiff('uno\ndos', 'uno\ndos')).toEqual([
      { kind: 'same', text: 'uno' },
      { kind: 'same', text: 'dos' },
    ]);
  });

  it('si se quita todo, todas las líneas son quitadas', () => {
    expect(lineDiff('uno\ndos', '')).toEqual([
      { kind: 'del', text: 'uno' },
      { kind: 'del', text: 'dos' },
    ]);
  });

  it('si se añade todo, todas las líneas son añadidas', () => {
    expect(lineDiff('', 'uno\ndos')).toEqual([
      { kind: 'add', text: 'uno' },
      { kind: 'add', text: 'dos' },
    ]);
  });

  it('respeta líneas repetidas con la subsecuencia común más larga', () => {
    expect(lineDiff('a\nb\na', 'a\nc\na')).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'del', text: 'b' },
      { kind: 'add', text: 'c' },
      { kind: 'same', text: 'a' },
    ]);
    expect(lineDiff('a\na', 'a')).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'del', text: 'a' },
    ]);
  });

  it('con textos vacíos no devuelve líneas', () => {
    expect(lineDiff('', '')).toEqual([]);
  });

  it('conserva las líneas en blanco internas y no inventa una última vacía', () => {
    expect(lineDiff('uno\n\ndos\n', 'uno\n\ntres\n')).toEqual([
      { kind: 'same', text: 'uno' },
      { kind: 'same', text: '' },
      { kind: 'del', text: 'dos' },
      { kind: 'add', text: 'tres' },
    ]);
  });
});
