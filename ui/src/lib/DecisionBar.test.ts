import { describe, expect, it } from 'vitest';
import { render, within } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import DecisionBar from './DecisionBar.svelte';

function raw(html: string) {
  return createRawSnippet(() => ({ render: () => html }));
}

function renderBar(overrides: Record<string, unknown> = {}) {
  const actions = raw(
    '<button type="button">Aprobar propuesta</button>',
  );
  return render(DecisionBar, {
    title: '¿Seguimos con este plan?',
    note: 'Nadie ha tocado tu código todavía.',
    tone: 'turn',
    actions,
    ...overrides,
  });
}

describe('DecisionBar', () => {
  it('anuncia el título como estado y deja la nota fuera del estado', () => {
    const { container } = renderBar();
    const status = within(container).getByRole('status');
    expect(status).toHaveTextContent('¿Seguimos con este plan?');
    expect(status).toHaveAttribute('tabindex', '-1');
    expect(status).not.toHaveTextContent('Nadie ha tocado tu código todavía.');
    expect(container.textContent).toContain(
      'Nadie ha tocado tu código todavía.',
    );
  });

  it('permite enfocar el título desde fuera con focusTitle', () => {
    const { container, component } = renderBar();
    const title = within(container).getByRole('status');
    expect(title).not.toHaveFocus();
    component.focusTitle();
    expect(title).toHaveFocus();
  });

  it('mantiene título y botones fuera de la zona desplazable', () => {
    const notices = raw('<p data-testid="notice">Aviso importante</p>');
    const form = raw('<label>Comentario <textarea></textarea></label>');
    const { container } = renderBar({ notices, form, noticeCount: 3 });
    const scroll = container.querySelector('.decision-scroll') as HTMLElement;
    expect(scroll).not.toBeNull();
    expect(scroll).toHaveClass('has-more');
    expect(within(scroll).getByTestId('notice')).toBeInTheDocument();
    expect(within(scroll).getByLabelText('Comentario')).toBeInTheDocument();
    expect(within(scroll).queryByRole('status')).not.toBeInTheDocument();
    expect(
      within(scroll).queryByRole('button', { name: 'Aprobar propuesta' }),
    ).not.toBeInTheDocument();
    expect(
      within(container).getByRole('button', { name: 'Aprobar propuesta' }),
    ).toBeInTheDocument();
    expect(container.querySelector('.decision-head')).not.toBeNull();
  });

  it('muestra junto a los botones cuántos avisos hay antes de decidir', () => {
    const notices = raw('<p>Aviso uno</p><p>Aviso dos</p><p>Aviso tres</p>');
    const { container } = renderBar({ notices, noticeCount: 3 });
    const count = within(container).getByText('3 avisos antes de decidir');
    expect(count).toBeInTheDocument();
    expect(count.closest('.decision-scroll')).toBeNull();
    expect(container.querySelector('.decision-scroll')).toHaveClass(
      'has-more',
    );
  });

  it('con un solo aviso no muestra el contador ni el borde de continuación', () => {
    const notices = raw('<p>Aviso uno</p>');
    const { container } = renderBar({ notices, noticeCount: 1 });
    expect(
      within(container).queryByText(/avisos antes de decidir/),
    ).not.toBeInTheDocument();
    expect(container.querySelector('.decision-scroll')).not.toHaveClass(
      'has-more',
    );
  });

  it('aplica el tono de la barra', () => {
    for (const tone of ['turn', 'work', 'done', 'idle'] as const) {
      const result = renderBar({ tone });
      expect(result.container.querySelector('footer')).toHaveClass(
        `tone-${tone}`,
      );
      result.unmount();
    }
  });

  it('limita la barra al 55 % y desplaza solo avisos y formulario', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/DecisionBar.svelte'),
      'utf8',
    );
    expect(source).toContain('max-height: 55vh');
    expect(source).toContain('overflow-y: auto');
    expect(source).toContain('flex-wrap: wrap');
  });
});
