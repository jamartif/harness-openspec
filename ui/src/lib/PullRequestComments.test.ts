import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import PullRequestComments from './PullRequestComments.svelte';
import type { PullComments } from './api';

function makeResult(overrides: Partial<PullComments> = {}): PullComments {
  return {
    number: 7,
    repo: 'equipo/proyecto',
    upToDate: true,
    truncated: false,
    open: true,
    comments: [
      {
        id: 'c1',
        kind: 'thread',
        author: 'ana',
        body: 'Cambia esto',
        path: 'src/a.rs',
        line: 10,
        outdated: false,
        url: 'https://github.com/equipo/proyecto/pull/7#discussion_r1',
        at: '2026-12-24T10:00:00Z',
        replies: [],
      },
    ],
    ...overrides,
  };
}

function props(overrides: Record<string, unknown> = {}) {
  return {
    id: 'comments',
    runId: 'r1',
    loading: false,
    result: makeResult(),
    selected: [],
    note: '',
    requestText: 'Petición',
    onToggle: vi.fn(),
    onSelectAll: vi.fn(),
    onClearAll: vi.fn(),
    onNoteChange: vi.fn(),
    ...overrides,
  };
}

describe('PullRequestComments', () => {
  it('muestra la lista con sitio, autor, texto y respuestas más tenues', () => {
    const result = makeResult({
      comments: [
        {
          ...makeResult().comments[0],
          body: 'Línea uno\nLínea dos',
          replies: [{ author: 'luis', body: 'Respuesta literal' }],
        },
      ],
    });
    render(PullRequestComments, props({ result }));

    const checkbox = screen.getByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    expect(checkbox).not.toBeChecked();
    expect(document.querySelector('.comment-body')?.textContent).toBe(
      'Línea uno\nLínea dos',
    );
    const reply = screen.getByText('Respuesta literal');
    expect(reply).toBeInTheDocument();
    expect(reply.closest('.comment-replies')).not.toBeNull();
  });

  it('trata el HTML de los comentarios como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(
      PullRequestComments,
      props({
        result: makeResult({
          comments: [
            {
              ...makeResult().comments[0],
              body: payload,
              replies: [{ author: 'luis', body: `<b>${payload}</b>` }],
            },
          ],
        }),
      }),
    );

    expect(screen.getByText(payload)).toBeInTheDocument();
    expect(screen.getByText(`<b>${payload}</b>`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('b')).toBeNull();
  });

  it('empieza desmarcado y avisa de lo que no cabe, qué falta y si la rama tiene otros commits', () => {
    render(
      PullRequestComments,
      props({
        result: makeResult({ truncated: true, upToDate: false }),
      }),
    );

    expect(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).not.toBeChecked();
    expect(
      screen.getByText(
        'Hay comentarios que no caben aquí o están cortados. Míralos en GitHub.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'La rama de la pull request tiene otros commits. Si ya subiste una corrección, sigue desde ella. Si no, trae esos commits a harness/r1 en tu repositorio y vuelve a intentarlo.',
      ),
    ).toBeInTheDocument();
  });

  it('estado vacío y estado cerrado', () => {
    const rendered = render(
      PullRequestComments,
      props({ result: makeResult({ comments: [] }) }),
    );
    expect(
      screen.getByText('No hay comentarios pendientes en la pull request.'),
    ).toBeInTheDocument();

    rendered.rerender(
      props({ result: makeResult({ open: false, comments: [] }) }),
    );
    expect(
      screen.getByText('La pull request ya no está abierta.'),
    ).toBeInTheDocument();
  });

  it('alterna Elegir todos y Quitar todos', async () => {
    const onSelectAll = vi.fn();
    const onClearAll = vi.fn();
    const result = makeResult({
      comments: [
        makeResult().comments[0],
        { ...makeResult().comments[0], id: 'c2', path: 'src/b.rs' },
      ],
    });
    const rendered = render(
      PullRequestComments,
      props({ result, selected: ['c1', 'c2'], onSelectAll, onClearAll }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Quitar todos' }));
    expect(onClearAll).toHaveBeenCalledTimes(1);

    await rendered.rerender(
      props({ result, selected: [], onSelectAll, onClearAll }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Elegir todos' }));
    expect(onSelectAll).toHaveBeenCalledTimes(1);
  });

  it('avisa del cambio de una casilla', async () => {
    const onToggle = vi.fn();
    render(PullRequestComments, props({ onToggle }));
    await fireEvent.click(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    );
    expect(onToggle).toHaveBeenCalledWith('c1', true);
  });

  it('muestra la nota y la petición desplegable', async () => {
    const onNoteChange = vi.fn();
    const rendered = render(
      PullRequestComments,
      props({ note: 'Nota actual', onNoteChange }),
    );

    const note = screen.getByLabelText('Algo más que añadir (opcional)');
    expect(note).toHaveValue('Nota actual');
    await fireEvent.input(note, { target: { value: 'Nota nueva' } });
    expect(onNoteChange).toHaveBeenLastCalledWith('Nota nueva');

    const summary = screen.getByText('Ver la petición');
    expect(summary.closest('details')).not.toHaveAttribute('open');
    await fireEvent.click(summary);
    expect(within(rendered.container).getByText('Petición')).toBeInTheDocument();
  });

  it('reserva un alto limitado con desplazamiento propio para la lista', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/PullRequestComments.svelte'),
      'utf8',
    );
    expect(source).toMatch(/\.comments-list\s*\{[^}]*max-height:\s*14rem/s);
    expect(source).toMatch(/\.comments-list\s*\{[^}]*position:\s*relative/s);
    expect(source).toMatch(/\.comments-list\s*\{[^}]*overflow-y:\s*auto/s);
    expect(source).toMatch(
      /\.comment-body,\s*\.reply-body\s*\{[^}]*white-space:\s*pre-wrap/s,
    );
    expect(source).toMatch(
      /\.comment-body,\s*\.reply-body\s*\{[^}]*overflow-wrap:\s*anywhere/s,
    );
  });
});
