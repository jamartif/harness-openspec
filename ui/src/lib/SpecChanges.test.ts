import { describe, expect, it } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import SpecChanges from './SpecChanges.svelte';
import type { SpecChange } from './api';

function makeChange(overrides: Partial<SpecChange> = {}): SpecChange {
  return {
    capability: 'cesta',
    requirement: 'Envío gratis',
    kind: 'modified',
    before: 'El envío es gratis desde 50 €.',
    after: 'El envío es gratis desde 40 €.',
    ...overrides,
  };
}

describe('SpecChanges', () => {
  it('si no hay cambios no muestra el apartado', () => {
    const { container } = render(SpecChanges, { specChanges: [] });
    expect(container.querySelector('.spec-changes')).toBeNull();
    expect(
      screen.queryByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).not.toBeInTheDocument();
  });

  it('muestra nombre, capacidad y recuento con singular y plural, omitiendo la parte que sea 0', () => {
    render(SpecChanges, {
      specChanges: [
        makeChange({
          requirement: 'Requisito dos',
          capability: 'pagos',
          before: 'uno\ndos',
          after: 'uno\ntres',
        }),
        makeChange({
          requirement: 'Requisito uno',
          capability: 'cuenta',
          before: 'a',
          after: 'a\nb',
        }),
        makeChange({
          requirement: 'Requisito solo quita',
          capability: 'cuenta',
          before: 'a\nb',
          after: 'a',
        }),
      ],
    });

    expect(
      screen.getByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).toBeInTheDocument();
    expect(screen.getByText('Requisito dos')).toBeInTheDocument();
    expect(screen.getByText('pagos')).toBeInTheDocument();
    expect(screen.getByText('se quita 1 línea y se añade 1 línea')).toBeInTheDocument();
    expect(screen.getByText('se añade 1 línea')).toBeInTheDocument();
    expect(screen.getByText('se quita 1 línea')).toBeInTheDocument();
    expect(screen.queryByText('se quitan 0 líneas')).not.toBeInTheDocument();
    expect(screen.queryByText('se añaden 0 líneas')).not.toBeInTheDocument();
  });

  it('usa plural y no cuenta las líneas en blanco en los recuentos', () => {
    render(SpecChanges, {
      specChanges: [
        makeChange({
          before: 'uno\n\ndos',
          after: 'uno\n\ntres\ncuatro',
        }),
      ],
    });
    expect(
      screen.getByText('se quita 1 línea y se añaden 2 líneas'),
    ).toBeInTheDocument();
  });

  it('un requisito quitado dice que se quita entero y se abre con su texto', () => {
    render(SpecChanges, {
      specChanges: [
        makeChange({
          kind: 'removed',
          requirement: 'Requisito viejo',
          before: 'Regla que desaparece.',
          after: '',
        }),
      ],
    });
    expect(screen.getByText('se quita entero')).toBeInTheDocument();
    const details = screen.getByText('Requisito viejo').closest('details')!;
    expect(details).toHaveAttribute('open');
    expect(within(details).getByText('Regla que desaparece.')).toBeInTheDocument();
    expect(within(details).getByText('Quitada:')).toBeInTheDocument();
  });

  it('se abre si quita líneas y se cierra si solo añade', () => {
    render(SpecChanges, {
      specChanges: [
        makeChange({
          requirement: 'Quita algo',
          before: 'viejo',
          after: 'nuevo',
        }),
        makeChange({
          requirement: 'Solo añade',
          before: 'igual',
          after: 'igual\nnuevo',
        }),
      ],
    });

    expect(
      screen.getByText('Quita algo').closest('details'),
    ).toHaveAttribute('open');
    expect(
      screen.getByText('Solo añade').closest('details'),
    ).not.toHaveAttribute('open');
  });

  it('pinta las líneas con su marca y texto oculto para lectores de pantalla', () => {
    render(SpecChanges, {
      specChanges: [
        makeChange({
          before: 'igual\nvieja',
          after: 'igual\nnueva',
        }),
      ],
    });

    const lineaQuitada = screen.getByText('vieja').closest('.spec-line') as HTMLElement;
    expect(lineaQuitada).toHaveClass('del');
    expect(within(lineaQuitada).getByText('Quitada:')).toHaveClass(
      'visually-hidden',
    );
    expect(within(lineaQuitada).getByText('-')).toBeInTheDocument();

    const lineaAnadida = screen.getByText('nueva').closest('.spec-line') as HTMLElement;
    expect(lineaAnadida).toHaveClass('add');
    expect(within(lineaAnadida).getByText('Añadida:')).toHaveClass(
      'visually-hidden',
    );
    expect(within(lineaAnadida).getByText('+')).toBeInTheDocument();

    const lineaIgual = screen.getByText('igual').closest('.spec-line') as HTMLElement;
    expect(lineaIgual).toHaveClass('same');
    expect(within(lineaIgual).queryByText(/Quitada:|Añadida:/)).toBeNull();
  });

  it('muestra el HTML y el Markdown de las especificaciones como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(SpecChanges, {
      specChanges: [
        makeChange({
          requirement: `Requisito ${payload}`,
          before: `Regla **no** es Markdown ${payload}`,
          after: 'Regla nueva **tampoco**',
        }),
      ],
    });

    expect(document.body.textContent).toContain(`Requisito ${payload}`);
    expect(
      document.body.textContent,
    ).toContain(`Regla **no** es Markdown ${payload}`);
    expect(document.body.textContent).toContain('Regla nueva **tampoco**');
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('strong')).toBeNull();
  });
});
