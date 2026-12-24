import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import Documents from './Documents.svelte';

describe('Documents', () => {
  it('muestra cada documento desplegable con el primero abierto y Markdown con formato', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const { container } = render(Documents, {
      documents: [
        {
          path: 'proposal.md',
          content: `# Propuesta\nCon **énfasis** y ${payload}`,
        },
        { path: 'tasks.md', content: '- [ ] Tarea pendiente' },
      ],
    });

    const items = [...container.querySelectorAll('details.document-item')];
    expect(items).toHaveLength(2);
    expect(items[0]).toHaveAttribute('open');
    expect(items[1]).not.toHaveAttribute('open');
    expect(screen.getByText('proposal.md')).toBeInTheDocument();
    expect(screen.getByText('tasks.md')).toBeInTheDocument();

    expect(screen.getByRole('heading', { name: 'Propuesta' })).toBeInTheDocument();
    expect(screen.getByText('énfasis').tagName).toBe('STRONG');
    expect(document.body.textContent).toContain(payload);
    expect(document.body.textContent).not.toContain('# Propuesta');
    expect(screen.getByRole('checkbox')).toBeDisabled();
    expect(document.querySelector('img')).toBeNull();
  });

  it('sin documentos lo dice', () => {
    render(Documents, { documents: [] });
    expect(screen.getByText('No hay documentos.')).toBeInTheDocument();
  });
});
