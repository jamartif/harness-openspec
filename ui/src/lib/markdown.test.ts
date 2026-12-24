import { describe, expect, it } from 'vitest';
import { render } from '@testing-library/svelte';
import Markdown from './Markdown.svelte';
import { parseInline, parseMarkdown } from './markdown';

describe('parseMarkdown', () => {
  it('reconoce encabezados de # a #### y deja literal el resto', () => {
    const blocks = parseMarkdown('# Uno\n## Dos\n### Tres\n#### Cuatro\n##### Cinco');
    expect(blocks).toHaveLength(5);
    expect(blocks[0]).toMatchObject({ type: 'heading', level: 1 });
    expect(blocks[3]).toMatchObject({ type: 'heading', level: 4 });
    expect(blocks[4]).toMatchObject({ type: 'paragraph' });
  });

  it('normaliza CRLF y no pierde texto en listas con anidación', () => {
    const blocks = parseMarkdown(
      '- Uno\r\n  - Dos\r\n  - [ ] Tarea\r\n- [x] Hecha\r\n\r\n1. Primero\r\n2. Segundo\r\n',
    );
    expect(blocks).toHaveLength(2);
    const first = blocks[0];
    expect(first.type).toBe('list');
    if (first.type !== 'list') return;
    expect(first.ordered).toBe(false);
    expect(first.items).toHaveLength(2);
    expect(first.items[0].sublist?.items).toHaveLength(2);
    expect(first.items[0].sublist?.items[1].checked).toBe(false);
    expect(first.items[1].checked).toBe(true);
    const second = blocks[1];
    expect(second).toMatchObject({ type: 'list', ordered: true });
  });

  it('mantiene un bloque de código sin cerrar', () => {
    const blocks = parseMarkdown('```\nsin cerrar\nlinea');
    expect(blocks).toEqual([
      { type: 'code', text: 'sin cerrar\nlinea' },
    ]);
  });

  it('reconoce tablas simples', () => {
    const blocks = parseMarkdown(
      '| Nombre | Estado |\n| --- | --- |\n| Uno | **Listo** |\n| Dos | Pendiente |',
    );
    expect(blocks).toHaveLength(1);
    expect(blocks[0]).toMatchObject({ type: 'table' });
    if (blocks[0].type !== 'table') return;
    expect(blocks[0].head).toHaveLength(2);
    expect(blocks[0].rows).toHaveLength(2);
  });
});

describe('Markdown', () => {
  it('pinta encabezados con el desplazamiento y tope en h6', () => {
    const { container } = render(Markdown, {
      source: '# Uno\n\n## Dos\n\n### Tres\n\n#### Cuatro',
    });
    expect(container.querySelector('h2')?.textContent).toBe('Uno');
    expect(container.querySelector('h3')?.textContent).toBe('Dos');
    expect(container.querySelector('h4')?.textContent).toBe('Tres');
    expect(container.querySelector('h5')?.textContent).toBe('Cuatro');

    const shifted = render(Markdown, {
      source: '# Uno\n\n## Dos\n\n### Tres\n\n#### Cuatro',
      headingOffset: 3,
    });
    expect(shifted.container.querySelector('h4')?.textContent).toBe('Uno');
    expect(shifted.container.querySelector('h5')?.textContent).toBe('Dos');
    const sixes = shifted.container.querySelectorAll('h6');
    expect(sixes).toHaveLength(2);
    expect(sixes[0].textContent).toBe('Tres');
    expect(sixes[1].textContent).toBe('Cuatro');
  });

  it('pinta negrita, código en línea y enlaces como texto con su dirección', () => {
    const { container } = render(Markdown, {
      source: 'Texto **fuerte** y `código` y [enlace](https://ejemplo.es).',
    });
    const strong = container.querySelector('strong');
    expect(strong?.textContent).toBe('fuerte');
    const code = container.querySelector('code');
    expect(code?.textContent).toBe('código');
    expect(container.querySelector('a')).toBeNull();
    expect(container.textContent).toContain('enlace (https://ejemplo.es)');
  });

  it('pinta listas anidadas, numeradas y casillas', () => {
    const { container } = render(Markdown, {
      source:
        '- Uno\n  - Dos\n  - [ ] Pendiente\n- [x] Hecha\n\n1. Primero\n2. Segundo',
    });
    const lists = container.querySelectorAll('ul, ol');
    expect(lists).toHaveLength(3);
    expect(lists[0].tagName).toBe('UL');
    expect(lists[1].tagName).toBe('UL');
    expect(lists[2].tagName).toBe('OL');
    const checkboxes = container.querySelectorAll<HTMLInputElement>(
      'input[type="checkbox"]',
    );
    expect(checkboxes).toHaveLength(2);
    expect(checkboxes[0].checked).toBe(false);
    expect(checkboxes[1].checked).toBe(true);
    expect(container.textContent).toContain('Segundo');
  });

  it('pinta bloques de código cerrados y sin cerrar sin interpretar su contenido', () => {
    const { container } = render(Markdown, {
      source:
        '```\nconst valor = **no**;\n```\n\n```\nsin cerrar\n# no es título',
    });
    const blocks = container.querySelectorAll('pre code');
    expect(blocks).toHaveLength(2);
    expect(blocks[0].textContent).toBe('const valor = **no**;');
    expect(blocks[1].textContent).toBe('sin cerrar\n# no es título');
    expect(container.querySelector('strong')).toBeNull();
    expect(container.querySelector('h2')).toBeNull();
  });

  it('pinta tablas con celdas con formato', () => {
    const { container } = render(Markdown, {
      source:
        '| Nombre | Estado |\n| --- | --- |\n| Uno | **Listo** |\n| Dos | Pendiente |',
    });
    expect(container.querySelectorAll('th')).toHaveLength(2);
    expect(container.querySelectorAll('tbody tr')).toHaveLength(2);
    expect(container.querySelector('td strong')?.textContent).toBe('Listo');
    expect(container.textContent).toContain('Pendiente');
  });

  it('muestra el HTML tal cual y no crea elementos ejecutables', () => {
    const source =
      '<img src=x onerror=alert(1)> <script>alert(2)</script> <span title="**literal**">x</span>';
    const { container } = render(Markdown, { source });
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('script')).toBeNull();
    expect(container.querySelector('span')).toBeNull();
    expect(container.textContent).toContain(source);
  });

  it('no pierde texto con marcadores sin cerrar', () => {
    const source =
      '**negrita sin cerrar\n`código sin cerrar\n[enlace](sin cerrar';
    const { container } = render(Markdown, { source });
    expect(container.textContent).toContain('**negrita sin cerrar');
    expect(container.textContent).toContain('`código sin cerrar');
    expect(container.textContent).toContain('[enlace](sin cerrar');
  });

  it('con texto vacío no pinta contenido y con CRLF no deja retornos', () => {
    const empty = render(Markdown, { source: '' });
    expect(empty.container.textContent?.trim()).toBe('');
    expect(empty.container.querySelector('.markdown')?.children).toHaveLength(0);

    const crlf = render(Markdown, {
      source: '## Título\r\n\r\nTexto con **negrita**\r\n\r\n- Uno\r\n- Dos\r\n',
    });
    expect(crlf.container.querySelector('h3')?.textContent).toBe('Título');
    expect(crlf.container.querySelector('strong')?.textContent).toBe('negrita');
    expect(crlf.container.querySelectorAll('li')).toHaveLength(2);
    expect(crlf.container.textContent).not.toContain('\r');
  });

  it('no pierde una línea muy larga sin espacios', () => {
    const long = 'a'.repeat(5000);
    const { container } = render(Markdown, {
      source: `${long} fin`,
    });
    expect(container.querySelector('p')?.textContent).toBe(`${long} fin`);
  });
});

describe('listas y código como los escriben los modelos', () => {
  it('une las líneas de continuación y no reinicia la numeración', () => {
    const blocks = parseMarkdown(
      '1. Uno\n   sigue\n\n2. Dos\n   - Anidado\n     sigue\n\nFin',
    );
    expect(blocks).toHaveLength(2);
    const list = blocks[0];
    if (list.type !== 'list') throw new Error('se esperaba una lista');
    expect(list.items.map((item) => item.inline)).toEqual([
      [{ type: 'text', text: 'Uno\nsigue' }],
      [{ type: 'text', text: 'Dos' }],
    ]);
    expect(list.items[1].sublist?.items[0].inline).toEqual([
      { type: 'text', text: 'Anidado\nsigue' },
    ]);
  });

  it('conserva el número inicial tras un bloque de código', () => {
    const blocks = parseMarkdown('1. Uno\n   ```sh\n   ls\n   ```\n2. Dos');
    expect(blocks.map((block) => block.type)).toEqual(['list', 'code', 'list']);
    expect(blocks[2]).toMatchObject({ start: 2 });
  });

  it('admite comillas invertidas dobles y no pierde las que no cierran', () => {
    expect(parseInline('``a`b`` y ``')).toEqual([
      { type: 'code', text: 'a`b' },
      { type: 'text', text: ' y ``' },
    ]);
  });
});
