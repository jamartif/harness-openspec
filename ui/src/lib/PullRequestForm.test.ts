import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import PullRequestForm from './PullRequestForm.svelte';

function props(overrides: Record<string, unknown> = {}) {
  return {
    id: 'pr',
    title: 'Añadir envío gratis',
    body: '## Por qué\n\nTexto propuesto.',
    draft: false,
    repo: 'equipo/proyecto',
    base: 'main',
    head: 'harness/r1',
    onTitleChange: vi.fn(),
    onBodyChange: vi.fn(),
    onDraftChange: vi.fn(),
    onSubmit: vi.fn(),
    ...overrides,
  };
}

describe('PullRequestForm', () => {
  it('muestra los campos etiquetados, la casilla y dónde se publicará', () => {
    render(PullRequestForm, props());

    const title = screen.getByLabelText('Título');
    expect(title).toHaveValue('Añadir envío gratis');
    const body = screen.getByLabelText('Descripción');
    expect(body).toHaveValue('## Por qué\n\nTexto propuesto.');
    const draft = screen.getByRole('checkbox', { name: 'Crear como borrador' });
    expect(draft).not.toBeChecked();
    expect(
      screen.getByText(
        'Se publicará en equipo/proyecto, de harness/r1 a main, con tu sesión de GitHub.',
      ),
    ).toBeInTheDocument();
  });

  it('avisa de los cambios de texto y de la casilla', async () => {
    const user = userEvent.setup();
    const onTitleChange = vi.fn();
    const onBodyChange = vi.fn();
    const onDraftChange = vi.fn();
    render(
      PullRequestForm,
      props({ onTitleChange, onBodyChange, onDraftChange }),
    );

    await user.clear(screen.getByLabelText('Título'));
    await user.type(screen.getByLabelText('Título'), 'Otro título');
    expect(onTitleChange).toHaveBeenLastCalledWith('Otro título');

    await user.type(screen.getByLabelText('Descripción'), ' más');
    expect(onBodyChange).toHaveBeenLastCalledWith(
      '## Por qué\n\nTexto propuesto. más',
    );

    await user.click(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    );
    expect(onDraftChange).toHaveBeenCalledWith(true);
  });

  it('envía con Cmd+Intro o Ctrl+Intro solo si se puede crear', async () => {
    const onSubmit = vi.fn();
    const title = props({ onSubmit });
    const rendered = render(PullRequestForm, title);
    const titleInput = screen.getByLabelText('Título');
    const bodyInput = screen.getByLabelText('Descripción');

    await fireEvent.keyDown(titleInput, { key: 'Enter', metaKey: true });
    expect(onSubmit).toHaveBeenCalledTimes(1);
    await fireEvent.keyDown(bodyInput, { key: 'Enter', ctrlKey: true });
    expect(onSubmit).toHaveBeenCalledTimes(2);

    await rendered.rerender({ ...title, title: '   ' });
    await fireEvent.keyDown(screen.getByLabelText('Título'), {
      key: 'Enter',
      metaKey: true,
    });
    await rendered.rerender({
      ...title,
      title: 'a'.repeat(257),
    });
    await fireEvent.keyDown(screen.getByLabelText('Título'), {
      key: 'Enter',
      metaKey: true,
    });
    await rendered.rerender({
      ...title,
      body: 'b'.repeat(60_001),
    });
    await fireEvent.keyDown(screen.getByLabelText('Descripción'), {
      key: 'Enter',
      ctrlKey: true,
    });
    expect(onSubmit).toHaveBeenCalledTimes(2);

    await rendered.rerender({ ...title, disabled: true });
    await fireEvent.keyDown(screen.getByLabelText('Título'), {
      key: 'Enter',
      metaKey: true,
    });
    expect(onSubmit).toHaveBeenCalledTimes(2);
  });

  it('explica los límites superados y desactiva los campos mientras envía', async () => {
    const base = props();
    const rendered = render(PullRequestForm, {
      ...base,
      title: 'a'.repeat(257),
      body: 'b'.repeat(60_001),
    });

    expect(
      screen.getByText('El título no puede superar los 256 caracteres.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('La descripción no puede superar los 60.000 caracteres.'),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Título')).toHaveAttribute(
      'aria-invalid',
      'true',
    );
    expect(screen.getByLabelText('Descripción')).toHaveAttribute(
      'aria-invalid',
      'true',
    );

    await rendered.rerender({ ...base, disabled: true });
    expect(screen.getByLabelText('Título')).toBeDisabled();
    expect(screen.getByLabelText('Descripción')).toBeDisabled();
    expect(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    ).toBeDisabled();
    expect(
      screen.queryByText('El título no puede superar los 256 caracteres.'),
    ).not.toBeInTheDocument();
  });

  it('da a la descripción un alto que deja ver el destino y desplazamiento propio', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/PullRequestForm.svelte'),
      'utf8',
    );
    expect(source).toMatch(
      /\.decision-form textarea\s*\{[^}]*height:\s*9rem/s,
    );
    expect(source).toMatch(
      /\.decision-form textarea\s*\{[^}]*overflow-y:\s*auto/s,
    );
    expect(source).toMatch(
      /\.decision-form textarea\s*\{[^}]*position:\s*relative/s,
    );
    expect(source).toMatch(
      /\.publish-line\s*\{[^}]*overflow-wrap:\s*anywhere/s,
    );
  });
});
