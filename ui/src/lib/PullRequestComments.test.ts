import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import PullRequestComments from './PullRequestComments.svelte';
import type { FailedCheck, PullComments } from './api';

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
    failedChecks: [],
    checksPending: false,
    ...overrides,
  };
}

function makeCheck(overrides: Partial<FailedCheck> = {}): FailedCheck {
  return {
    id: 'check:CI/verify',
    name: 'verify',
    workflow: 'CI',
    summary: null,
    log: 'primera línea\núltima línea',
    logError: false,
    url: 'https://github.com/equipo/proyecto/actions/runs/1',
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

  it('muestra primero las comprobaciones y su registro plegado fuera de la etiqueta', () => {
    const result = makeResult({
      failedChecks: [
        makeCheck(),
        makeCheck({
          id: 'check:CI/lint',
          name: 'lint',
          workflow: null,
          log: null,
          summary: 'lint falló\nrevisa el estilo',
        }),
      ],
    });
    const { container } = render(PullRequestComments, props({ result }));

    const checks = screen.getAllByRole('checkbox');
    expect(checks).toHaveLength(3);
    expect(checks[0]).toHaveAccessibleName(
      'Comprobación verify, falla en GitHub',
    );
    expect(checks[1]).toHaveAccessibleName(
      'Comprobación lint, falla en GitHub',
    );
    expect(checks[2]).toHaveAccessibleName('src/a.rs, línea 10, ana');
    expect(container.querySelector('.check-workflow')?.textContent).toBe('CI');
    expect(screen.getAllByText('falla en GitHub')).toHaveLength(2);

    const logSummary = screen.getByText('Ver el final del registro');
    const logDetails = logSummary.closest('details');
    expect(logDetails).not.toBeNull();
    expect(logDetails?.closest('label')).toBeNull();
    expect(logDetails?.querySelector('pre')?.textContent).toBe(
      'primera línea\núltima línea',
    );
    expect(logDetails).not.toHaveAttribute('open');

    const summaryDetails = screen
      .getByText('Ver el resumen')
      .closest('details');
    expect(summaryDetails?.closest('label')).toBeNull();
    expect(summaryDetails?.querySelector('pre')?.textContent).toBe(
      'lint falló\nrevisa el estilo',
    );
    expect(screen.getByRole('checkbox', { name: 'Comprobación lint, falla en GitHub' })).not.toBeChecked();
  });

  it('avisa cuando no se pudo leer el registro y no hay resumen', () => {
    render(
      PullRequestComments,
      props({
        result: makeResult({
          comments: [],
          failedChecks: [
            makeCheck({
              log: null,
              summary: null,
              logError: true,
            }),
          ],
        }),
      }),
    );
    expect(
      screen.getByText('No se pudo leer su registro.'),
    ).toBeInTheDocument();
    expect(screen.queryByText('Ver el final del registro')).not.toBeInTheDocument();
    expect(screen.queryByText('Ver el resumen')).not.toBeInTheDocument();
  });

  it('trata el HTML del registro y del resumen como texto literal', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const result = makeResult({
      comments: [],
      failedChecks: [
        makeCheck({ log: payload }),
        makeCheck({
          id: 'status:seguridad',
          name: 'seguridad',
          workflow: null,
          log: null,
          summary: `<b>${payload}</b>`,
        }),
      ],
    });
    render(PullRequestComments, props({ result }));

    expect(screen.getByText(payload)).toBeInTheDocument();
    expect(screen.getByText(`<b>${payload}</b>`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('b')).toBeNull();
  });

  it('avisa de comprobaciones en marcha', () => {
    render(
      PullRequestComments,
      props({
        result: makeResult({
          comments: [],
          failedChecks: [],
          checksPending: true,
        }),
      }),
    );
    expect(
      screen.getByText(
        'Hay comprobaciones en marcha: pueden aparecer más fallos.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'No hay comentarios pendientes ni comprobaciones que fallen.',
      ),
    ).toBeInTheDocument();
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

  it('estado vacío, cerrado y respuesta sin los campos nuevos', () => {
    const rendered = render(
      PullRequestComments,
      props({ result: makeResult({ comments: [] }) }),
    );
    expect(
      screen.getByText(
        'No hay comentarios pendientes ni comprobaciones que fallen.',
      ),
    ).toBeInTheDocument();

    rendered.rerender(
      props({ result: makeResult({ open: false, comments: [] }) }),
    );
    expect(
      screen.getByText('La pull request ya no está abierta.'),
    ).toBeInTheDocument();

    const legacy = makeResult({ comments: [] });
    delete legacy.failedChecks;
    delete legacy.checksPending;
    rendered.rerender(props({ result: legacy }));
    expect(
      screen.getByText(
        'No hay comentarios pendientes ni comprobaciones que fallen.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(
        'Hay comprobaciones en marcha: pueden aparecer más fallos.',
      ),
    ).not.toBeInTheDocument();
  });

  it('solo con comprobaciones muestra la lista, la nota y la petición', () => {
    render(
      PullRequestComments,
      props({
        result: makeResult({
          comments: [],
          failedChecks: [makeCheck()],
        }),
      }),
    );
    expect(
      screen.getByRole('checkbox', {
        name: 'Comprobación verify, falla en GitHub',
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText('Algo más que añadir (opcional)'),
    ).toBeInTheDocument();
    expect(screen.getByText('Ver la petición')).toBeInTheDocument();
  });

  it('alterna Elegir todos y Quitar todos contando comprobaciones y comentarios', async () => {
    const onSelectAll = vi.fn();
    const onClearAll = vi.fn();
    const result = makeResult({
      comments: [
        makeResult().comments[0],
        { ...makeResult().comments[0], id: 'c2', path: 'src/b.rs' },
      ],
      failedChecks: [makeCheck()],
    });
    const rendered = render(
      PullRequestComments,
      props({
        result,
        selected: ['c1', 'c2'],
        onSelectAll,
        onClearAll,
      }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Elegir todos' }));
    expect(onSelectAll).toHaveBeenCalledTimes(1);

    await rendered.rerender(
      props({
        result,
        selected: ['check:CI/verify', 'c1', 'c2'],
        onSelectAll,
        onClearAll,
      }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Quitar todos' }));
    expect(onClearAll).toHaveBeenCalledTimes(1);

    await rendered.rerender(
      props({ result, selected: [], onSelectAll, onClearAll }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'Elegir todos' }));
    expect(onSelectAll).toHaveBeenCalledTimes(2);
  });

  it('avisa del cambio de una casilla de comentario o de comprobación', async () => {
    const onToggle = vi.fn();
    render(
      PullRequestComments,
      props({
        onToggle,
        result: makeResult({ failedChecks: [makeCheck()] }),
      }),
    );
    await fireEvent.click(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    );
    expect(onToggle).toHaveBeenLastCalledWith('c1', true);
    await fireEvent.click(
      screen.getByRole('checkbox', {
        name: 'Comprobación verify, falla en GitHub',
      }),
    );
    expect(onToggle).toHaveBeenLastCalledWith('check:CI/verify', true);
  });

  it('muestra la espera con comentarios y comprobaciones', () => {
    render(
      PullRequestComments,
      props({ loading: true, result: null }),
    );
    expect(
      screen.getByText('Buscando comentarios y comprobaciones…'),
    ).toBeInTheDocument();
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

  it('reserva un alto limitado con desplazamiento propio para la lista y los registros', () => {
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
    expect(source).toMatch(
      /\.request-preview pre\s*\{[^}]*max-height:\s*12rem/s,
    );
    expect(source).toMatch(
      /\.request-preview pre\s*\{[^}]*position:\s*relative/s,
    );
    expect(source).toMatch(
      /\.request-preview pre\s*\{[^}]*overflow:\s*auto/s,
    );
    expect(source).toMatch(
      /\.request-preview pre\s*\{[^}]*white-space:\s*pre-wrap/s,
    );
    expect(source).toMatch(
      /\.request-preview pre\s*\{[^}]*overflow-wrap:\s*anywhere/s,
    );
  });
});
