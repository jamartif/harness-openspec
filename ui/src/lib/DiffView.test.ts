import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import DiffView from './DiffView.svelte';

function filePatch(
  path: string,
  added: number,
  prefix = 'a',
): string {
  const lines = [
    `diff --git ${prefix}/${path} ${prefix === 'a' ? 'b' : prefix}/${path}`,
    `--- ${prefix}/${path}`,
    `+++ ${prefix === 'a' ? 'b' : prefix}/${path}`,
    `@@ -0,0 +1,${added} @@`,
  ];
  for (let index = 0; index < added; index += 1) {
    lines.push(`+línea ${index + 1}`);
  }
  return lines.join('\n') + '\n';
}

function simplePatch(path: string, oldLine: string, newLine: string): string {
  return [
    `diff --git a/${path} b/${path}`,
    `--- a/${path}`,
    `+++ b/${path}`,
    '@@ -1 +1 @@',
    `-${oldLine}`,
    `+${newLine}`,
    '',
  ].join('\n');
}

describe('DiffView', () => {
  it('muestra primero el código y después openspec plegado, con su número de líneas', async () => {
    const patch =
      simplePatch('openspec/cambio/specs/cambio/spec.md', 'vieja', 'nueva') +
      simplePatch('src/app.ts', 'const a = 1;', 'const a = 2;');

    const { container } = render(DiffView, { patch });

    const files = container.querySelectorAll('details.diff-file');
    expect(files).toHaveLength(2);
    expect(files[0]).toHaveAttribute('open');
    expect(files[0].querySelector('summary')).toHaveTextContent('src/app.ts');
    expect(files[1]).not.toHaveAttribute('open');
    expect(files[1].querySelector('summary')).toHaveTextContent(
      'openspec/cambio/specs/cambio/spec.md',
    );
    expect(files[1].querySelector('summary')).toHaveTextContent('2 líneas');

    expect(screen.getByText('-const a = 1;')).toBeInTheDocument();
    expect(screen.getByText('+const a = 2;')).toBeInTheDocument();
    expect(screen.queryByText('-vieja')).not.toBeInTheDocument();
    expect(screen.queryByText('+nueva')).not.toBeInTheDocument();

    await fireEvent.click(files[1].querySelector('summary')!);
    expect(files[1]).toHaveAttribute('open');
    expect(screen.getByText('-vieja')).toBeInTheDocument();
    expect(screen.getByText('+nueva')).toBeInTheDocument();
  });

  it('pliega un archivo de más de 2000 líneas y no lo dibuja hasta abrirlo', async () => {
    const patch = filePatch('src/grande.ts', 2001);
    const { container } = render(DiffView, { patch });
    const file = container.querySelector('details.diff-file')!;
    expect(file).not.toHaveAttribute('open');
    expect(file.querySelector('summary')).toHaveTextContent('2001 líneas');
    expect(screen.queryByText('+línea 1')).not.toBeInTheDocument();

    await fireEvent.click(file.querySelector('summary')!);
    expect(screen.getByText('+línea 1')).toBeInTheDocument();
    expect(screen.getByText('+línea 2001')).toBeInTheDocument();
  });

  it('no pliega un archivo de 2000 líneas si el total no pasa de 5000', () => {
    const { container } = render(DiffView, { patch: filePatch('src/mediano.ts', 2000) });
    const file = container.querySelector('details.diff-file')!;
    expect(file).toHaveAttribute('open');
    expect(screen.getByText('+línea 1')).toBeInTheDocument();
  });

  it('pliega todos los archivos si el total pasa de 5000 líneas', () => {
    const patch =
      filePatch('src/uno.ts', 1800) +
      filePatch('src/dos.ts', 1800) +
      filePatch('src/tres.ts', 1801);
    const { container } = render(DiffView, { patch });
    const files = [...container.querySelectorAll('details.diff-file')];
    expect(files).toHaveLength(3);
    for (const file of files) {
      expect(file).not.toHaveAttribute('open');
    }
    expect(screen.queryByText('+línea 1')).not.toBeInTheDocument();
  });

  it('muestra siempre permisos y renombrados aunque estén plegados', () => {
    const patch = [
      'diff --git a/viejo nombre.txt b/nuevo nombre.txt',
      'similarity index 100%',
      'rename from viejo nombre.txt',
      'rename to nuevo nombre.txt',
      'diff --git a/scripts/run.sh b/scripts/run.sh',
      'old mode 100644',
      'new mode 100755',
      '',
    ].join('\n');
    const { container } = render(DiffView, { patch });
    const files = [...container.querySelectorAll('details.diff-file')];
    const summaryText = files.map((file) => file.querySelector('summary')!.textContent).join(' ');
    expect(summaryText).toContain('viejo nombre.txt');
    expect(summaryText).toContain('nuevo nombre.txt');
    expect(summaryText).toContain('Renombrado');
    expect(summaryText).toContain('100644');
    expect(summaryText).toContain('100755');
    expect(files[0]).toHaveAttribute('open');
    expect(files[1]).toHaveAttribute('open');
  });

  it('distingue añadidos y quitados por color y por el signo', () => {
    const patch = simplePatch('src/a.ts', 'viejo', 'nuevo');
    const { container } = render(DiffView, { patch });
    const removed = screen.getByText('-viejo');
    const added = screen.getByText('+nuevo');
    expect(removed.closest('.diff-line')).toHaveClass('del');
    expect(added.closest('.diff-line')).toHaveClass('add');
    expect(removed.textContent?.startsWith('-')).toBe(true);
    expect(added.textContent?.startsWith('+')).toBe(true);
    expect(container.querySelector('img')).toBeNull();
  });

  it('avisa de un archivo binario y enseña en crudo lo desconocido', async () => {
    const patch = [
      'diff --git a/img.bin b/img.bin',
      'index 1..2 100644',
      'Binary files a/img.bin and b/img.bin differ',
      'línea rara sin clasificar',
      '',
    ].join('\n');
    const { container } = render(DiffView, { patch });
    expect(screen.getByText(/contenido de este archivo es binario/)).toBeInTheDocument();
    expect(screen.getByText('línea rara sin clasificar')).toBeInTheDocument();
    expect(container.querySelector('img')).toBeNull();
  });

  it('no interpreta HTML del contenido del patch', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(DiffView, { patch: simplePatch('src/x.ts', 'a', payload) });
    expect(screen.getByText(`+${payload}`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });

  it('muestra «Sin cambios.» con un patch vacío', () => {
    render(DiffView, { patch: '' });
    expect(screen.getByText('Sin cambios.')).toBeInTheDocument();
  });

  it('abre el archivo indicado por openPath aunque sea de openspec y lo lleva a la vista', async () => {
    const patch =
      simplePatch('openspec/cambio/specs/cambio/spec.md', 'vieja', 'nueva') +
      simplePatch('src/app.ts', 'const a = 1;', 'const a = 2;');
    const scrollIntoView = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrollIntoView;
    try {
      const { container } = render(DiffView, {
        patch,
        openPath: 'openspec/cambio/specs/cambio/spec.md',
      });
      const files = [...container.querySelectorAll('details.diff-file')];
      expect(files[0]).toHaveAttribute('open');
      expect(files[1]).toHaveAttribute('open');
      expect(screen.getByText('-vieja')).toBeInTheDocument();
      await vi.waitFor(() => expect(scrollIntoView).toHaveBeenCalled());
    } finally {
      if (original) {
        Element.prototype.scrollIntoView = original;
      } else {
        delete (Element.prototype as Partial<Element>).scrollIntoView;
      }
    }
  });

  it('muestra el cambio de modo sin «→» ni «·»', () => {
    const patch = [
      'diff --git a/scripts/run.sh b/scripts/run.sh',
      'old mode 100644',
      'new mode 100755',
      '',
    ].join('\n');
    const { container } = render(DiffView, { patch });
    const text = container.textContent ?? '';
    expect(text).toContain('Modo 100644 a 100755');
    expect(text).not.toContain('→');
    expect(text).not.toContain('·');
  });
});
