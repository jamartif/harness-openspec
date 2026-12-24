import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const css = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');

describe('sistema visual en app.css', () => {
  it('declara los colores exactos en claro y en oscuro', () => {
    for (const token of [
      '--lienzo: #eef1f5;',
      '--hoja: #fff;',
      '--linea: #d5dbe5;',
      '--tinta: #18202e;',
      '--tenue: #5b6678;',
      '--turno: #cf1746;',
      '--turno-f: #fdebf0;',
      '--turno-t: #fff;',
      '--maq: #27627f;',
      '--maq-f: #e1eef4;',
      '--bien: #1d7348;',
      '--bien-f: #e2f3e9;',
      '--ojo: #8a5200;',
      '--ojo-f: #fdf0d9;',
      '--cod: #f1f4f8;',
      '--mas: #1d7348;',
      '--mas-f: #e2f3e9;',
      '--menos: #94452c;',
      '--menos-f: #f8e9e3;',
    ]) {
      expect(css).toContain(token);
    }

    for (const token of [
      '--lienzo: #171c26;',
      '--hoja: #212835;',
      '--linea: #38435a;',
      '--tinta: #e9edf4;',
      '--tenue: #a2aec1;',
      '--turno: #ff7d9c;',
      '--turno-f: #43202f;',
      '--turno-t: #2c0713;',
      '--maq: #8cc8e4;',
      '--maq-f: #1d3a49;',
      '--bien: #7fd3a3;',
      '--bien-f: #1c3c2d;',
      '--ojo: #f2c274;',
      '--ojo-f: #42331a;',
      '--cod: #1a202b;',
      '--mas: #7fd3a3;',
      '--mas-f: #1c3c2d;',
      '--menos: #eda58d;',
      '--menos-f: #442c25;',
    ]) {
      expect(css).toContain(token);
    }
  });

  it('conserva las propiedades antiguas como alias', () => {
    for (const alias of [
      '--bg: var(--lienzo);',
      '--surface: var(--hoja);',
      '--text: var(--tinta);',
      '--muted: var(--tenue);',
      '--border: var(--linea);',
      '--accent: var(--tinta);',
      '--accent-text: var(--lienzo);',
      '--problem: var(--ojo);',
      '--error: var(--ojo);',
    ]) {
      expect(css).toContain(alias);
    }
  });

  it('define los botones normal, primary y turn con alto mínimo de 32px', () => {
    expect(css).toContain('min-height: 32px;');
    expect(css).toContain('button.primary');
    expect(css).toContain('button.turn');
    expect(css).toContain('background: var(--turno);');
    expect(css).toContain('outline: 2px solid var(--tinta);');
  });

  it('monta el marco de la ventana con una fila real de 28px y sin pantallas antiguas', () => {
    expect(css).toContain('grid-template-rows: 28px minmax(0, 1fr);');
    expect(css).toContain('.titlebar');
    expect(css).toContain('height: 28px;');
    expect(css).not.toContain('.screen-legacy');
    expect(css).toContain('overflow-y: auto;');
    const contentRule = css.match(/\.content\s*\{([^}]*)\}/)?.[1] ?? '';
    expect(contentRule).toContain('min-height: 0');
    expect(contentRule).toContain('overflow: hidden');
    expect(contentRule).not.toContain('padding');
    expect(contentRule).not.toContain('max-width');
  });

  it('conserva las clases globales que usan las demás pantallas', () => {
    for (const selector of [
      '.notice',
      '.hint',
      '.muted',
      '.field',
      '.field-error',
      '.visually-hidden',
    ]) {
      expect(css).toContain(selector);
    }
  });
});
