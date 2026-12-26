import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet } from 'svelte';
import DeliveredDecision from './DeliveredDecision.svelte';
import type {
  FailedCheck,
  PullComments,
  PullRequestDraft,
  PullRequestInfo,
  Remote,
  Run,
} from './api';
import { correctionRequest } from './pullRequestComments';
import { makeConfig, makeRun } from '../test/fixtures';

function deliveredRun(overrides: Partial<Run> = {}): Run {
  return makeRun({
    id: 'r1',
    phase: { name: 'delivered' },
    project: makeConfig({ repo: '/tmp/proyecto', baseBranch: 'main' }),
    ...overrides,
  });
}

const origin: Remote = {
  name: 'origin',
  url: 'https://github.com/equipo/proyecto.git',
};
const upstream: Remote = {
  name: 'upstream',
  url: 'git@github.com:otro/proyecto.git',
};

function copySnippet() {
  return createRawSnippet(() => ({
    render: () => '<button type="button">Copiar órdenes</button>',
  }));
}

const githubLinks = {
  branch: 'https://github.com/equipo/proyecto/tree/harness/r1',
  pullRequest: 'https://github.com/equipo/proyecto/compare/main...harness/r1?expand=1',
};

function pushedRun(overrides: Partial<Run> = {}): Run {
  return deliveredRun({
    pushed: {
      remote: 'origin',
      commit: 'abc123',
      at: '2026-12-24T10:00:00Z',
      links: githubLinks,
    },
    ...overrides,
  });
}

function makePullRequest(
  overrides: Partial<PullRequestInfo> = {},
): PullRequestInfo {
  return {
    number: 7,
    url: 'https://github.com/equipo/proyecto/pull/7',
    state: 'open',
    draft: false,
    review: 'approved',
    checks: { passed: 3, pending: 1, failed: [] },
    repo: 'equipo/proyecto',
    checkedAt: '2026-12-24T10:10:00Z',
    ...overrides,
  };
}

function draftData(
  overrides: Partial<PullRequestDraft> = {},
): PullRequestDraft {
  return {
    title: 'Añadir envío gratis',
    body: '## Por qué\n\nTexto propuesto.',
    repo: 'equipo/proyecto',
    base: 'main',
    head: 'harness/r1',
    problem: null,
    ...overrides,
  };
}

function commentsData(
  overrides: Partial<PullComments> = {},
): PullComments {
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
      {
        id: 'c2',
        kind: 'comment',
        author: null,
        body: 'Comentario general',
        path: null,
        line: null,
        outdated: false,
        url: 'https://github.com/equipo/proyecto/pull/7#issuecomment-1',
        at: '2026-12-24T10:01:00Z',
        replies: [],
      },
    ],
    failedChecks: [],
    checksPending: false,
    ...overrides,
  };
}

function makeFailedCheck(
  overrides: Partial<FailedCheck> = {},
): FailedCheck {
  return {
    id: 'check:CI/verify',
    name: 'verify',
    workflow: 'CI',
    summary: null,
    log: 'fallo en el paso\n##[error]pruebas',
    logError: false,
    url: 'https://github.com/equipo/proyecto/actions/runs/1',
    ...overrides,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

function renderDecision(
  overrides: Partial<Parameters<typeof DeliveredDecision>[1]> = {},
) {
  const onPush = vi.fn().mockResolvedValue(true);
  const onOpen = vi.fn().mockResolvedValue(undefined);
  return render(DeliveredDecision, {
    run: deliveredRun(),
    targets: [origin],
    pushing: false,
    error: null,
    copyActions: copySnippet(),
    onPush,
    onOpen,
    ...overrides,
  });
}

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('DeliveredDecision: tabla de estados', () => {
  it('con remotos y sin subir pregunta, explica rama y remoto y usa el tono de barra done', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    const { container } = renderDecision({ onPush });

    expect(screen.getByRole('status')).toHaveTextContent(
      '¿Subo también la rama?',
    );
    expect(
      screen.getByText(
        'harness/r1 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();
    expect(container.querySelector('footer.decision-bar')).toHaveClass(
      'tone-done',
    );
    expect(container.querySelector('footer.decision-bar')).not.toHaveClass(
      'tone-turn',
    );
    expect(screen.queryByLabelText('Remoto')).not.toBeInTheDocument();

    const push = screen.getByRole('button', { name: 'Subir rama' });
    expect(push).toHaveClass('primary');
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();

    await user.click(push);
    expect(onPush).toHaveBeenCalledTimes(1);
    expect(onPush).toHaveBeenCalledWith('origin');
  });

  it('con varios remotos ofrece un select etiquetado, elige origin al principio y actualiza la nota', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    renderDecision({
      targets: [upstream, origin],
      onPush,
    });

    const select = screen.getByLabelText('Remoto');
    expect(select).toHaveValue('origin');
    expect(
      within(select)
        .getAllByRole('option')
        .map((option) => option.textContent),
    ).toEqual(['upstream', 'origin']);
    expect(
      screen.getByText(
        'harness/r1 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();

    await user.selectOptions(select, 'upstream');
    expect(
      screen.getByText(
        'harness/r1 irá a upstream (git@github.com:otro/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Subir rama' }));
    expect(onPush).toHaveBeenCalledWith('upstream');
  });

  it('si no hay origin elige el primer remoto', () => {
    renderDecision({ targets: [upstream] });
    expect(
      screen.getByText(
        'harness/r1 irá a upstream (git@github.com:otro/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();
  });

  it('subiendo muestra el título, el remoto y desactiva Subir rama sin pedir otra vez', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    const { container } = renderDecision({
      targets: [upstream, origin],
      pushing: true,
      onPush,
    });

    expect(screen.getByRole('status')).toHaveTextContent(
      'Subiendo la rama…',
    );
    expect(screen.getByText('origin')).toBeInTheDocument();
    expect(container.querySelector('footer.decision-bar')).toHaveClass(
      'tone-done',
    );
    const push = screen.getByRole('button', { name: 'Subir rama' });
    expect(push).toBeDisabled();
    await user.click(push);
    expect(onPush).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();
  });

  it('al pulsar Subir rama se desactiva mientras la petición sigue en curso', async () => {
    const user = userEvent.setup();
    let finish!: (value: boolean) => void;
    const onPush = vi.fn(
      () =>
        new Promise<boolean>((resolve) => {
          finish = resolve;
        }),
    );
    renderDecision({ onPush });

    const push = screen.getByRole('button', { name: 'Subir rama' });
    await user.click(push);
    expect(screen.getByRole('status')).toHaveTextContent(
      'Subiendo la rama…',
    );
    const pushingButton = screen.getByRole('button', { name: 'Subir rama' });
    expect(pushingButton).toBeDisabled();
    await user.click(pushingButton);
    expect(onPush).toHaveBeenCalledTimes(1);

    await act(async () => {
      finish(true);
    });
    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Subir rama' }),
      ).not.toBeDisabled(),
    );
  });

  it('si falló mantiene la pregunta, enseña el error como aviso y ofrece Reintentar', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    renderDecision({
      targets: [upstream, origin],
      error:
        'No se ha podido conectar con «origin».\nfatal: unable to access https://ejemplo\nsegunda línea',
      onPush,
    });

    expect(screen.getByRole('status')).toHaveTextContent(
      '¿Subo también la rama?',
    );
    expect(
      screen.getByText(
        'harness/r1 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent(
      'No se ha podido conectar con «origin».',
    );
    expect(
      within(alert).getByText('Detalle de git').closest('details'),
    ).not.toBeNull();
    expect(within(alert).getByText('Detalle de git').closest('details')).not.toHaveAttribute(
      'open',
    );
    const pre = alert.querySelector('pre');
    expect(pre).not.toBeNull();
    expect(pre?.textContent).toBe(
      'fatal: unable to access https://ejemplo\nsegunda línea',
    );
    expect(screen.queryByRole('button', { name: 'Subir rama' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();
    expect(screen.getByLabelText('Remoto')).toHaveValue('origin');

    await user.selectOptions(screen.getByLabelText('Remoto'), 'upstream');
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onPush).toHaveBeenCalledWith('upstream');
  });

  it('un error de una línea no muestra Detalle de git y el detalle se pinta como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const first = renderDecision({
      error: 'La rama ya no está en tu repositorio.',
    });
    expect(screen.getByRole('alert')).toHaveTextContent(
      'La rama ya no está en tu repositorio.',
    );
    expect(screen.queryByText('Detalle de git')).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Reintentar' }),
    ).toBeInTheDocument();
    first.unmount();

    renderDecision({ error: `No se ha podido subir.\n${payload}` });
    expect(screen.getByText(payload)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });

  it('en otros servicios como GitLab mantiene la pantalla de hoy con Ver la rama y Crear pull request', async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const run = deliveredRun({
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://gitlab.com/equipo/proyecto/-/tree/harness/r1',
          pullRequest:
            'https://gitlab.com/equipo/proyecto/-/merge_requests/new?merge_request%5Bsource_branch%5D=harness%2Fr1',
        },
      },
      pullRequest: makePullRequest(),
    });
    renderDecision({ run, onOpen });

    expect(screen.getByRole('status')).toHaveTextContent('Rama subida');
    expect(screen.getByText('harness/r1 en origin')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Subir rama' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Ver la rama' }));
    expect(onOpen).toHaveBeenLastCalledWith('branch');
    await user.click(screen.getByRole('button', { name: 'Crear pull request' }));
    expect(onOpen).toHaveBeenLastCalledWith('pullRequest');
  });

  it('subida sin enlaces no ofrece Ver la rama ni Crear pull request', () => {
    const run = deliveredRun({
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: null,
      },
    });
    renderDecision({ run });

    expect(screen.getByText('harness/r1 en origin')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Ver la rama' })).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Crear pull request' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();
  });

  it('sin remotos deja la barra Entregada como hoy', () => {
    renderDecision({ targets: [] });

    expect(screen.getByRole('status')).toHaveTextContent('Entregada');
    expect(screen.getByText('harness/r1')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Subir rama' })).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Remoto')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copiar órdenes' })).toBeInTheDocument();
  });

  it('al cambiar de ejecución reinicia la elección de remoto', async () => {
    const onPush = vi.fn().mockResolvedValue(true);
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const copy = copySnippet();
    const view = renderDecision({
      targets: [upstream, origin],
      onPush,
      onOpen,
      copyActions: copy,
    });
    const select = screen.getByLabelText('Remoto');
    await userEvent.setup().selectOptions(select, 'upstream');
    expect(select).toHaveValue('upstream');

    await view.rerender({
      run: deliveredRun({ id: 'r2' }),
      targets: [upstream, origin],
      pushing: false,
      error: null,
      notices: undefined,
      noticeCount: 0,
      copyActions: copy,
      onPush,
      onOpen,
    });
    expect(screen.getByLabelText('Remoto')).toHaveValue('origin');
    expect(
      screen.getByText(
        'harness/r2 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge.',
      ),
    ).toBeInTheDocument();
  });
});

describe('DeliveredDecision: pull request en GitHub', () => {
  it('pide el borrador solo al pulsar Crear pull request y abre el formulario con foco en el título', async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const onPullRequestDraft = vi.fn().mockResolvedValue(draftData());
    const run = pushedRun();
    renderDecision({ run, onOpen, onPullRequestDraft });

    expect(screen.getByRole('status')).toHaveTextContent('Rama subida');
    expect(screen.getByText('harness/r1 en origin')).toBeInTheDocument();
    expect(onPullRequestDraft).not.toHaveBeenCalled();
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Ver la rama' }));
    expect(onOpen).toHaveBeenLastCalledWith('branch');
    await user.click(
      screen.getByRole('button', { name: 'Abrir en el navegador' }),
    );
    expect(onOpen).toHaveBeenLastCalledWith('pullRequest');

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    expect(onPullRequestDraft).toHaveBeenCalledTimes(1);
    expect(onPullRequestDraft).toHaveBeenCalledWith('r1');

    const title = await screen.findByLabelText('Título');
    expect(title).toHaveValue('Añadir envío gratis');
    expect(screen.getByLabelText('Descripción')).toHaveValue(
      '## Por qué\n\nTexto propuesto.',
    );
    expect(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    ).not.toBeChecked();
    expect(
      screen.getByText(
        'Se publicará en equipo/proyecto, de harness/r1 a main, con tu sesión de GitHub.',
      ),
    ).toBeInTheDocument();
    await waitFor(() => expect(title).toHaveFocus());
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Crear' })).toBeInTheDocument();
  });

  it('conserva lo editado y la casilla al cancelar y no vuelve a pedir el borrador al reabrir', async () => {
    const user = userEvent.setup();
    const onPullRequestDraft = vi.fn().mockResolvedValue(draftData());
    renderDecision({ run: pushedRun(), onPullRequestDraft });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    const title = await screen.findByLabelText('Título');
    const body = screen.getByLabelText('Descripción');
    await user.clear(title);
    await user.type(title, 'Otro título');
    await user.clear(body);
    await user.type(body, 'Otro cuerpo');
    await user.click(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    );

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();
    const opener = screen.getByRole('button', { name: 'Crear pull request' });
    await waitFor(() => expect(opener).toHaveFocus());

    await user.click(opener);
    expect(onPullRequestDraft).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText('Título')).toHaveValue('Otro título');
    expect(screen.getByLabelText('Descripción')).toHaveValue('Otro cuerpo');
    expect(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    ).toBeChecked();
  });

  it('desactiva Crear con el título vacío o fuera de límites y muestra el motivo', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun(),
      onPullRequestDraft: vi
        .fn()
        .mockResolvedValue(draftData({ title: '', body: '' })),
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    const title = await screen.findByLabelText('Título');
    const body = screen.getByLabelText('Descripción');
    const create = screen.getByRole('button', { name: 'Crear' });
    expect(create).toBeDisabled();

    await user.type(title, '   ');
    expect(create).toBeDisabled();
    await user.clear(title);
    await user.type(title, 'Título');
    expect(create).not.toBeDisabled();

    await fireEvent.input(title, { target: { value: 'a'.repeat(257) } });
    expect(create).toBeDisabled();
    expect(
      screen.getByText('El título no puede superar los 256 caracteres.'),
    ).toBeInTheDocument();

    await fireEvent.input(title, { target: { value: 'Título' } });
    await fireEvent.input(body, { target: { value: 'b'.repeat(60_001) } });
    expect(create).toBeDisabled();
    expect(
      screen.getByText(
        'La descripción no puede superar los 60.000 caracteres.',
      ),
    ).toBeInTheDocument();

    await fireEvent.input(body, { target: { value: '' } });
    expect(create).not.toBeDisabled();
  });

  it('crea con Cmd+Intro, desactiva mientras envía y conserva el texto si falla', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onCreatePullRequest = vi.fn().mockReturnValue(pending.promise);
    renderDecision({
      run: pushedRun(),
      onPullRequestDraft: vi.fn().mockResolvedValue(draftData()),
      onCreatePullRequest,
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    const title = await screen.findByLabelText('Título');
    const body = screen.getByLabelText('Descripción');
    await user.clear(title);
    await user.type(title, 'Título editado');
    await user.clear(body);
    await user.type(body, 'Descripción editada');
    await user.click(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    );

    await fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
    expect(onCreatePullRequest).toHaveBeenCalledTimes(1);
    expect(onCreatePullRequest).toHaveBeenCalledWith(
      'r1',
      'Título editado',
      'Descripción editada',
      true,
    );
    const create = screen.getByRole('button', { name: 'Crear' });
    expect(create).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled();
    expect(title).toBeDisabled();
    expect(body).toBeDisabled();

    pending.resolve(false);
    await flushMicrotasks();
    await waitFor(() => expect(create).not.toBeDisabled());
    expect(title).toHaveValue('Título editado');
    expect(body).toHaveValue('Descripción editada');
    expect(
      screen.getByRole('checkbox', { name: 'Crear como borrador' }),
    ).toBeChecked();
    expect(screen.getByLabelText('Título')).toBeInTheDocument();
  });

  it('al fallar muestra el error de gh con Detalle de gh y deja abrir en el navegador', async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const onPullRequestDraft = vi.fn().mockResolvedValue(draftData());
    const onCreatePullRequest = vi.fn().mockResolvedValue(false);
    const rendered = renderDecision({
      run: pushedRun(),
      onOpen,
      onPullRequestDraft,
      onCreatePullRequest,
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    const title = await screen.findByLabelText('Título');
    await user.type(title, ' editado');
    await user.click(screen.getByRole('button', { name: 'Crear' }));
    await waitFor(() => expect(onCreatePullRequest).toHaveBeenCalledTimes(1));

    await rendered.rerender({
      run: pushedRun(),
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError:
        'No se ha podido crear la pull request.\nfatal: HTTP 403',
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen,
      onPullRequestDraft,
      onCreatePullRequest,
    });

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('No se ha podido crear la pull request.');
    expect(
      within(alert).getByText('Detalle de gh').closest('details'),
    ).not.toBeNull();
    expect(alert.querySelector('pre')?.textContent).toBe('fatal: HTTP 403');
    expect(screen.getByLabelText('Título')).toHaveValue(
      'Añadir envío gratis editado',
    );
    await user.click(
      screen.getByRole('button', { name: 'Abrir en el navegador' }),
    );
    expect(onOpen).toHaveBeenLastCalledWith('pullRequest');
  });

  it('sin la CLI de GitHub explica cómo instalarla y deja abrir en el navegador y ver la rama', async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    renderDecision({
      run: pushedRun(),
      onOpen,
      onPullRequestDraft: vi
        .fn()
        .mockResolvedValueOnce(draftData({ problem: 'notInstalled' }))
        .mockResolvedValueOnce(draftData()),
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    expect(
      await screen.findByText(
        'Para crearla desde aquí instala la CLI de GitHub (gh) e inicia sesión con gh auth login.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Abrir en el navegador' }),
    );
    expect(onOpen).toHaveBeenLastCalledWith('pullRequest');
    await user.click(screen.getByRole('button', { name: 'Ver la rama' }));
    expect(onOpen).toHaveBeenLastCalledWith('branch');

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    expect(await screen.findByLabelText('Título')).toBeInTheDocument();
    expect(screen.queryByText(/instala la CLI de GitHub/)).not.toBeInTheDocument();
  });

  it('con la pull request guardada muestra número, estado, revisión, avisos y acciones', async () => {
    const user = userEvent.setup();
    const pendingRefresh = deferred<boolean>();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const onRefreshPullRequest = vi.fn().mockReturnValue(pendingRefresh.promise);
    const run = pushedRun({
      pullRequest: makePullRequest({
        number: 12,
        checks: { passed: 1, pending: 0, failed: ['lint', 'tests'] },
        review: 'changesRequested',
      }),
    });
    renderDecision({ run, onOpen, onRefreshPullRequest });

    expect(document.querySelector('.decision-title')).toHaveTextContent(
      'Pull request #12',
    );
    expect(
      screen.getByText(
        'Abierta · 1 comprobación pasa y 2 fallan · Piden cambios',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Crear pull request' }),
    ).not.toBeInTheDocument();
    const warning = document.querySelector(
      '[data-notice="pull-request-checks"]',
    ) as HTMLElement;
    expect(warning).toHaveTextContent('2 comprobaciones fallan en GitHub:');
    expect(within(warning).getByText('lint')).toBeInTheDocument();
    expect(within(warning).getByText('tests')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Ver la rama' }));
    expect(onOpen).toHaveBeenLastCalledWith('branch');
    await user.click(
      screen.getByRole('button', { name: 'Abrir en GitHub' }),
    );
    expect(onOpen).toHaveBeenLastCalledWith('pullRequest');

    const refresh = screen.getByRole('button', { name: 'Actualizar' });
    await user.click(refresh);
    expect(onRefreshPullRequest).toHaveBeenCalledTimes(1);
    expect(onRefreshPullRequest).toHaveBeenCalledWith('r1');
    expect(refresh).toBeDisabled();
    await user.click(refresh);
    expect(onRefreshPullRequest).toHaveBeenCalledTimes(1);
    pendingRefresh.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(refresh).not.toBeDisabled());
  });

  it('con la pull request guardada muestra solo una comprobación fallida y la nota con todas las partes', () => {
    renderDecision({
      run: pushedRun({
        pullRequest: makePullRequest({
          draft: true,
          checks: { passed: 3, pending: 1, failed: ['lint'] },
          review: 'required',
        }),
      }),
    });

    expect(
      screen.getByText(
        'Borrador · 3 comprobaciones pasan, 1 está en marcha y 1 falla · Falta la revisión',
      ),
    ).toBeInTheDocument();
    const warning = document.querySelector(
      '[data-notice="pull-request-checks"]',
    ) as HTMLElement;
    expect(warning).toHaveTextContent('1 comprobación falla en GitHub:');
    expect(within(warning).getByText('lint')).toBeInTheDocument();
  });

  it('un error al actualizar mantiene el estado y muestra Detalle de gh', async () => {
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const run = pushedRun({
      pullRequest: makePullRequest({
        state: 'closed',
        review: null,
        checks: { passed: 0, pending: 0, failed: [] },
      }),
    });
    const rendered = renderDecision({ run, onOpen });
    expect(screen.getByText('Cerrada')).toBeInTheDocument();

    await rendered.rerender({
      run,
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError: 'No se pudo consultar.\ngh: sin conexión',
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen,
    });

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('No se pudo consultar.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('gh: sin conexión');
    expect(screen.getByText('Cerrada')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Abrir en GitHub' }),
    ).toBeInTheDocument();
  });

  it('un borrador que llega tarde tras cambiar de ejecución no abre el formulario de la nueva', async () => {
    const user = userEvent.setup();
    const pendingDraft = deferred<PullRequestDraft | null>();
    const onPullRequestDraft = vi
      .fn()
      .mockReturnValue(pendingDraft.promise);
    const rendered = renderDecision({
      run: pushedRun(),
      onPullRequestDraft,
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    expect(onPullRequestDraft).toHaveBeenCalledWith('r1');
    expect(screen.getByRole('button', { name: 'Crear pull request' })).toBeDisabled();

    await rendered.rerender({
      run: pushedRun({ id: 'r2' }),
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError: null,
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen: vi.fn(),
      onPullRequestDraft,
    });
    expect(screen.getByRole('button', { name: 'Crear pull request' })).not.toBeDisabled();

    pendingDraft.resolve(draftData({ title: 'Título tardío de r1' }));
    await flushMicrotasks();
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();
    expect(
      screen.queryByText('Título tardío de r1'),
    ).not.toBeInTheDocument();
  });

  it('una creación que llega tarde tras cambiar de ejecución no cierra el formulario nuevo', async () => {
    const user = userEvent.setup();
    const pendingCreate = deferred<boolean>();
    const onPullRequestDraft = vi.fn().mockResolvedValue(draftData());
    const onCreatePullRequest = vi.fn().mockReturnValue(pendingCreate.promise);
    const rendered = renderDecision({
      run: pushedRun(),
      onPullRequestDraft,
      onCreatePullRequest,
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    await user.click(await screen.findByRole('button', { name: 'Crear' }));
    expect(onCreatePullRequest).toHaveBeenCalledWith(
      'r1',
      'Añadir envío gratis',
      '## Por qué\n\nTexto propuesto.',
      false,
    );

    await rendered.rerender({
      run: pushedRun({ id: 'r2' }),
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError: null,
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen: vi.fn(),
      onPullRequestDraft,
      onCreatePullRequest,
    });
    expect(screen.queryByLabelText('Título')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Crear pull request' }),
    );
    const newTitle = await screen.findByLabelText('Título');
    expect(newTitle).toHaveValue('Añadir envío gratis');
    expect(onPullRequestDraft).toHaveBeenLastCalledWith('r2');

    pendingCreate.resolve(true);
    await flushMicrotasks();
    expect(screen.getByLabelText('Título')).toHaveValue('Añadir envío gratis');
    expect(screen.getByRole('button', { name: 'Crear' })).not.toBeDisabled();
  });
});

describe('DeliveredDecision: corregir comentarios', () => {
  function correctionRun(overrides: Partial<Run> = {}): Run {
    return deliveredRun({
      corrects: {
        runId: 'r0',
        remote: 'upstream',
        repo: 'equipo/proyecto',
        number: 12,
        url: 'https://github.com/equipo/proyecto/pull/12',
        branch: 'feature/x',
      },
      ...overrides,
    });
  }

  it('solo ofrece Corregir con pull request abierta y rama subida a GitHub', () => {
    const gitlab = deliveredRun({
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://gitlab.com/equipo/proyecto/-/tree/harness/r1',
          pullRequest: 'https://gitlab.com/equipo/proyecto/-/merge_requests/new',
        },
      },
      pullRequest: makePullRequest(),
    });
    const closed = pushedRun({
      pullRequest: makePullRequest({ state: 'closed' }),
    });

    for (const run of [gitlab, pushedRun(), closed]) {
      const rendered = renderDecision({ run });
      expect(
        screen.queryByRole('button', { name: 'Corregir' }),
      ).not.toBeInTheDocument();
      rendered.unmount();
    }

    renderDecision({ run: pushedRun({ pullRequest: makePullRequest() }) });
    expect(
      screen.getByRole('button', { name: 'Corregir' }),
    ).toBeInTheDocument();
  });

  it('al pulsar busca los comentarios, los muestra desmarcados y enfoca la primera casilla', async () => {
    const user = userEvent.setup();
    const pending = deferred<PullComments | null>();
    const onPullRequestComments = vi.fn().mockReturnValue(pending.promise);

    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments,
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(onPullRequestComments).toHaveBeenCalledWith('r1');
    expect(screen.getByText('Buscando comentarios y comprobaciones…')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    ).toBeDisabled();

    pending.resolve(commentsData());
    await flushMicrotasks();
    const first = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    expect(first).not.toBeChecked();
    expect(
      screen.getByRole('checkbox', { name: 'Comentario general, Sin autor' }),
    ).not.toBeChecked();
    await waitFor(() => expect(first).toHaveFocus());
    expect(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    ).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Elegir todos' })).toBeInTheDocument();
    expect(
      screen.getByLabelText('Algo más que añadir (opcional)'),
    ).toBeInTheDocument();
    expect(screen.getByText('Ver la petición')).toBeInTheDocument();
    expect(
      screen.getByText('Se enviarán a los modelos del proyecto.'),
    ).toBeInTheDocument();
  });

  it('Elegir todos alterna con Quitar todos y habilita Empezar corrección', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(commentsData()),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    const first = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    const second = screen.getByRole('checkbox', {
      name: 'Comentario general, Sin autor',
    });
    const start = screen.getByRole('button', { name: 'Empezar corrección' });
    expect(start).toBeDisabled();

    await user.click(screen.getByRole('button', { name: 'Elegir todos' }));
    expect(first).toBeChecked();
    expect(second).toBeChecked();
    expect(start).not.toBeDisabled();

    await user.click(screen.getByRole('button', { name: 'Quitar todos' }));
    expect(first).not.toBeChecked();
    expect(second).not.toBeChecked();
    expect(start).toBeDisabled();

    await user.click(first);
    expect(start).not.toBeDisabled();
    expect(screen.getByRole('button', { name: 'Elegir todos' })).toBeInTheDocument();
  });

  it('envía la petición exacta con la selección y la nota, y marca ocupado mientras empieza', async () => {
    const user = userEvent.setup();
    const result = commentsData({
      comments: [
        {
          ...commentsData().comments[0],
          body: 'Cambia\nesto',
          outdated: true,
          replies: [{ author: 'luis', body: 'Y esto' }],
        },
        commentsData().comments[1],
      ],
    });
    const pending = deferred<string | null>();
    const onStartCorrection = vi.fn().mockReturnValue(pending.promise);
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(result),
      onStartCorrection,
    });

    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    const first = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    await user.click(first);
    const note = screen.getByLabelText('Algo más que añadir (opcional)');
    await user.type(note, 'Sin tocar tests');

    const expected = correctionRequest(
      7,
      [],
      [result.comments[0]],
      'Sin tocar tests',
    );
    await user.click(screen.getByText('Ver la petición'));
    expect(
      screen.getByText('Ver la petición').closest('details')?.querySelector('pre')
        ?.textContent,
    ).toBe(expected);

    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );
    expect(onStartCorrection).toHaveBeenCalledWith('r1', expected);
    expect(first).toBeDisabled();
    expect(note).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled();

    pending.resolve('r2');
    await flushMicrotasks();
    expect(
      screen.queryByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Corregir' }),
    ).toBeInTheDocument();
  });

  it('sin comentarios avisa y no deja empezar', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi
        .fn()
        .mockResolvedValue(commentsData({ comments: [] })),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(
      await screen.findByText(
        'No hay comentarios pendientes ni comprobaciones que fallen.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('checkbox'),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Empezar corrección' }),
    ).not.toBeInTheDocument();
  });

  it('avisa si hay comentarios cortados o que no caben', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi
        .fn()
        .mockResolvedValue(commentsData({ truncated: true })),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(
      await screen.findByText(
        'Hay comentarios que no caben aquí o están cortados. Míralos en GitHub.',
      ),
    ).toBeInTheDocument();
  });

  it('si la rama tiene otros commits muestra los comentarios pero no ofrece empezar', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi
        .fn()
        .mockResolvedValue(commentsData({ upToDate: false })),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(
      await screen.findByText(
        'La rama de la pull request tiene otros commits. Si ya subiste una corrección, sigue desde ella. Si no, trae esos commits a harness/r1 en tu repositorio y vuelve a intentarlo.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Empezar corrección' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();
  });

  it('si la pull request ya no está abierta lo dice y no ofrece Empezar corrección', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi
        .fn()
        .mockResolvedValue(commentsData({ open: false })),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(
      await screen.findByText('La pull request ya no está abierta.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Empezar corrección' }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole('checkbox')).not.toBeInTheDocument();
  });

  it('al cancelar vuelve el foco a Corregir', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(commentsData()),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    const opener = screen.getByRole('button', { name: 'Corregir' });
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it('no repite el aviso de comprobaciones con el formulario abierto', async () => {
    const user = userEvent.setup();
    renderDecision({
      run: pushedRun({
        pullRequest: makePullRequest({
          checks: { passed: 0, pending: 0, failed: ['verify'] },
        }),
      }),
      onPullRequestComments: vi.fn().mockResolvedValue(commentsData()),
    });
    const notice = '1 comprobación falla en GitHub:';
    expect(screen.getByText(notice)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Corregir' }));
    await screen.findByRole('checkbox', { name: 'src/a.rs, línea 10, ana' });
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(screen.getByText(notice)).toBeInTheDocument();
  });

  it('al reabrir vuelve a leer los comentarios y conserva los elegidos', async () => {
    const user = userEvent.setup();
    const onPullRequestComments = vi.fn().mockResolvedValue(commentsData());
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments,
    });
    const name = 'src/a.rs, línea 10, ana';
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    await user.click(await screen.findByRole('checkbox', { name }));
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(await screen.findByRole('checkbox', { name })).toBeChecked();
    expect(onPullRequestComments).toHaveBeenCalledTimes(2);
  });

  it('si falla al empezar conserva la selección y la nota y muestra Detalle de gh', async () => {
    const user = userEvent.setup();
    const onPullRequestComments = vi.fn().mockResolvedValue(commentsData());
    const onStartCorrection = vi.fn().mockResolvedValue(null);
    const run = pushedRun({ pullRequest: makePullRequest() });
    const rendered = renderDecision({
      run,
      onPullRequestComments,
      onStartCorrection,
    });

    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    const first = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    await user.click(first);
    const note = screen.getByLabelText('Algo más que añadir (opcional)');
    await user.type(note, 'Nota que se conserva');
    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );
    await waitFor(() => expect(onStartCorrection).toHaveBeenCalledTimes(1));
    expect(first).toBeChecked();
    expect(note).toHaveValue('Nota que se conserva');

    await rendered.rerender({
      run,
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError: null,
      correctionError: 'No se pudo empezar la corrección.\nfatal: gh falló',
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen: vi.fn(),
      onPullRequestComments,
      onStartCorrection,
    });

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('No se pudo empezar la corrección.');
    expect(alert).toHaveTextContent('Detalle de gh');
    expect(alert.querySelector('pre')?.textContent).toBe('fatal: gh falló');
    expect(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).toBeChecked();
    expect(
      screen.getByLabelText('Algo más que añadir (opcional)'),
    ).toHaveValue('Nota que se conserva');
    expect(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    ).not.toBeDisabled();
  });

  it('una respuesta tardía tras cambiar de ejecución no abre comentarios en la nueva', async () => {
    const user = userEvent.setup();
    const pending = deferred<PullComments | null>();
    const onPullRequestComments = vi.fn().mockReturnValue(pending.promise);
    const rendered = renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments,
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(onPullRequestComments).toHaveBeenCalledWith('r1');

    await rendered.rerender({
      run: pushedRun({
        id: 'r2',
        pullRequest: makePullRequest({ number: 8 }),
      }),
      targets: [origin],
      pushing: false,
      error: null,
      pullRequestError: null,
      correctionError: null,
      noticeCount: 0,
      onPush: vi.fn(),
      onOpen: vi.fn(),
      onPullRequestComments,
    });
    expect(
      screen.getByRole('button', { name: 'Corregir' }),
    ).not.toBeDisabled();

    pending.resolve(commentsData());
    await flushMicrotasks();
    expect(
      screen.queryByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText('Buscando comentarios y comprobaciones…'),
    ).not.toBeInTheDocument();
  });

  it('muestra el HTML de los comentarios como texto literal', async () => {
    const user = userEvent.setup();
    const payload = '<img src=x onerror="window.__x=1">';
    const result = commentsData({
      comments: [
        {
          ...commentsData().comments[0],
          body: payload,
          replies: [{ author: 'luis', body: `<b>${payload}</b>` }],
        },
      ],
    });
    const { container } = renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(result),
    });
    await user.click(
      screen.getByRole('button', { name: 'Corregir' }),
    );
    expect(await screen.findByText(payload)).toBeInTheDocument();
    expect(screen.getByText(`<b>${payload}</b>`)).toBeInTheDocument();
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('b')).toBeNull();
    await user.click(
      screen.getByRole('checkbox', { name: 'src/a.rs, línea 10, ana' }),
    );
    await user.click(screen.getByText('Ver la petición'));
    expect(
      screen.getByText('Ver la petición').closest('details')?.querySelector('pre')
        ?.textContent,
    ).toContain(payload);
  });

  it('corrección entregada sin subir ofrece subir a la pull request o como rama aparte', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    renderDecision({
      run: correctionRun(),
      targets: [origin, upstream],
      onPush,
    });

    expect(screen.getByRole('status')).toHaveTextContent(
      '¿Subo la corrección a la pull request #12?',
    );
    expect(
      screen.getByText(
        'Irá a la rama feature/x en upstream. No se hace merge ni se responde a los comentarios.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText('Remoto')).not.toBeInTheDocument();

    await user.click(
      screen.getByRole('button', { name: 'Subir a la pull request' }),
    );
    expect(onPush).toHaveBeenCalledWith('upstream');

    await user.click(
      screen.getByRole('button', { name: 'Subir como rama aparte' }),
    );
    expect(onPush).toHaveBeenLastCalledWith('upstream', true);
  });

  it('si falla subir la corrección a la pull request muestra el error y deja subir como rama aparte', async () => {
    const user = userEvent.setup();
    const onPush = vi.fn().mockResolvedValue(true);
    renderDecision({
      run: correctionRun(),
      targets: [origin],
      error: 'No se pudo subir.\nfatal: rechazado',
      onPush,
    });

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('No se pudo subir.');
    expect(alert).toHaveTextContent('Detalle de git');
    expect(alert.querySelector('pre')?.textContent).toBe('fatal: rechazado');
    expect(
      screen.getByRole('button', { name: 'Subir a la pull request' }),
    ).toBeInTheDocument();
    const separate = screen.getByRole('button', {
      name: 'Subir como rama aparte',
    });
    expect(separate).toBeInTheDocument();
    await user.click(separate);
    expect(onPush).toHaveBeenLastCalledWith('upstream', true);
  });

  it('una corrección ya subida muestra la barra de la pull request con Corregir', () => {
    renderDecision({
      run: correctionRun({
        pushed: {
          remote: 'upstream',
          commit: 'abc123',
          at: '2026-12-24T10:00:00Z',
          links: githubLinks,
        },
        pullRequest: makePullRequest({ number: 12 }),
      }),
    });

    expect(document.querySelector('.decision-title')).toHaveTextContent(
      'Pull request #12',
    );
    expect(
      screen.getByRole('button', { name: 'Corregir' }),
    ).toBeInTheDocument();
  });

  it('muestra comprobaciones y comentarios juntos, avisa de pendientes y Elegir todos cuenta ambos', async () => {
    const user = userEvent.setup();
    const result = commentsData({
      failedChecks: [makeFailedCheck()],
      checksPending: true,
    });
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(result),
    });
    await user.click(screen.getByRole('button', { name: 'Corregir' }));

    const check = await screen.findByRole('checkbox', {
      name: 'Comprobación verify, falla en GitHub',
    });
    const first = screen.getByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    const second = screen.getByRole('checkbox', {
      name: 'Comentario general, Sin autor',
    });
    expect(
      screen.getByText(
        'Hay comprobaciones en marcha: pueden aparecer más fallos.',
      ),
    ).toBeInTheDocument();
    expect(check.compareDocumentPosition(first)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );

    const start = screen.getByRole('button', { name: 'Empezar corrección' });
    await user.click(screen.getByRole('button', { name: 'Elegir todos' }));
    expect(check).toBeChecked();
    expect(first).toBeChecked();
    expect(second).toBeChecked();
    expect(start).not.toBeDisabled();

    await user.click(screen.getByRole('button', { name: 'Quitar todos' }));
    expect(check).not.toBeChecked();
    expect(first).not.toBeChecked();
    expect(second).not.toBeChecked();
    expect(start).toBeDisabled();
  });

  it('solo con comprobaciones permite empezar y envía la petición exacta', async () => {
    const user = userEvent.setup();
    const result = commentsData({
      comments: [],
      failedChecks: [makeFailedCheck()],
    });
    const onStartCorrection = vi.fn().mockResolvedValue('r2');
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(result),
      onStartCorrection,
    });

    await user.click(screen.getByRole('button', { name: 'Corregir' }));
    const check = await screen.findByRole('checkbox', {
      name: 'Comprobación verify, falla en GitHub',
    });
    expect(document.querySelector('.decision-title')).toHaveTextContent(
      'Corregir la pull request #7',
    );
    const start = screen.getByRole('button', { name: 'Empezar corrección' });
    expect(start).toBeDisabled();

    await user.click(check);
    expect(start).not.toBeDisabled();
    const expected = correctionRequest(7, [makeFailedCheck()], []);
    await user.click(screen.getByText('Ver la petición'));
    expect(
      screen
        .getByText('Ver la petición')
        .closest('details')
        ?.querySelector('pre')?.textContent,
    ).toBe(expected);
    await user.click(start);
    expect(onStartCorrection).toHaveBeenCalledWith('r1', expected);
  });

  it('al reabrir conserva elegidos tanto comprobaciones como comentarios', async () => {
    const user = userEvent.setup();
    const result = commentsData({
      failedChecks: [makeFailedCheck()],
    });
    const onPullRequestComments = vi.fn().mockResolvedValue(result);
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments,
    });
    const checkName = 'Comprobación verify, falla en GitHub';
    const commentName = 'src/a.rs, línea 10, ana';
    await user.click(screen.getByRole('button', { name: 'Corregir' }));
    await user.click(await screen.findByRole('checkbox', { name: checkName }));
    await user.click(screen.getByRole('checkbox', { name: commentName }));
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    await user.click(screen.getByRole('button', { name: 'Corregir' }));
    expect(
      await screen.findByRole('checkbox', { name: checkName }),
    ).toBeChecked();
    expect(screen.getByRole('checkbox', { name: commentName })).toBeChecked();
  });

  it('una respuesta sin los campos nuevos no rompe y se trata como vacía', async () => {
    const user = userEvent.setup();
    const result = commentsData();
    delete result.failedChecks;
    delete result.checksPending;
    const onStartCorrection = vi.fn().mockResolvedValue('r2');
    renderDecision({
      run: pushedRun({ pullRequest: makePullRequest() }),
      onPullRequestComments: vi.fn().mockResolvedValue(result),
      onStartCorrection,
    });

    await user.click(screen.getByRole('button', { name: 'Corregir' }));
    const first = await screen.findByRole('checkbox', {
      name: 'src/a.rs, línea 10, ana',
    });
    expect(
      screen.queryByText(
        'Hay comprobaciones en marcha: pueden aparecer más fallos.',
      ),
    ).not.toBeInTheDocument();
    await user.click(first);
    await user.click(
      screen.getByRole('button', { name: 'Empezar corrección' }),
    );
    expect(onStartCorrection).toHaveBeenCalledWith(
      'r1',
      correctionRequest(7, [], [result.comments[0]]),
    );
  });
});

describe('DeliveredDecision: repositorio de un proyecto nuevo', () => {
  function projectRun(overrides: Partial<Run> = {}): Run {
    return deliveredRun({
      kind: 'project',
      project: makeConfig({ repo: '/tmp/mi proyecto', baseBranch: 'main' }),
      ...overrides,
    });
  }

  it('solo ofrece Crear repositorio en GitHub en un proyecto sin remotos ya leídos', () => {
    const loaded = renderDecision({
      run: projectRun(),
      targets: [],
      targetsLoaded: true,
    });
    expect(
      screen.getByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).toBeInTheDocument();
    loaded.unmount();

    const loading = renderDecision({
      run: projectRun(),
      targets: [],
      targetsLoaded: false,
    });
    expect(
      screen.queryByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).not.toBeInTheDocument();
    loading.unmount();

    const change = renderDecision({
      run: deliveredRun(),
      targets: [],
      targetsLoaded: true,
    });
    expect(
      screen.queryByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Subir rama' }),
    ).not.toBeInTheDocument();
    change.unmount();

    renderDecision({
      run: projectRun(),
      targets: [origin],
      targetsLoaded: true,
    });
    expect(
      screen.queryByRole('button', { name: 'Crear repositorio en GitHub' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Subir rama' }),
    ).toBeInTheDocument();
  });

  it('abre el formulario con el nombre saneado, la nota privada y el foco', async () => {
    const user = userEvent.setup();
    const onCreateRepository = vi.fn().mockResolvedValue(true);
    renderDecision({
      run: projectRun(),
      targets: [],
      targetsLoaded: true,
      onCreateRepository,
    });

    const open = screen.getByRole('button', {
      name: 'Crear repositorio en GitHub',
    });
    await user.click(open);

    const name = await screen.findByLabelText('Nombre');
    expect(name).toHaveValue('mi-proyecto');
    await waitFor(() => expect(name).toHaveFocus());
    expect(
      screen.getByText('Será privado. Se subirán main y harness/r1.'),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Crear y subir' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByLabelText('Nombre')).not.toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Crear repositorio en GitHub' }),
      ).toHaveFocus(),
    );
  });

  it('Crear y subir envía el nombre editado y cierra el formulario', async () => {
    const user = userEvent.setup();
    const onCreateRepository = vi.fn().mockResolvedValue(true);
    renderDecision({
      run: projectRun(),
      targets: [],
      targetsLoaded: true,
      onCreateRepository,
    });

    await user.click(
      screen.getByRole('button', { name: 'Crear repositorio en GitHub' }),
    );
    const name = await screen.findByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'tienda-nueva');
    await user.click(screen.getByRole('button', { name: 'Crear y subir' }));

    await waitFor(() =>
      expect(onCreateRepository).toHaveBeenCalledWith('r1', 'tienda-nueva'),
    );
    expect(screen.queryByLabelText('Nombre')).not.toBeInTheDocument();
  });

  it('si falla conserva el nombre y muestra el error como el de la subida', async () => {
    const user = userEvent.setup();
    const onCreateRepository = vi.fn().mockResolvedValue(false);
    const base = {
      run: projectRun(),
      targets: [] as Remote[],
      targetsLoaded: true,
      pushing: false,
      error: null as string | null,
      onPush: vi.fn(),
      onOpen: vi.fn(),
      onCreateRepository,
    };
    const view = render(DeliveredDecision, base);

    await user.click(
      screen.getByRole('button', { name: 'Crear repositorio en GitHub' }),
    );
    const name = await screen.findByLabelText('Nombre');
    await user.clear(name);
    await user.type(name, 'tienda-ocupada');
    await user.click(screen.getByRole('button', { name: 'Crear y subir' }));
    await waitFor(() => expect(onCreateRepository).toHaveBeenCalledTimes(1));

    await view.rerender({
      ...base,
      error: 'Ya existe un repositorio con ese nombre.\ngh: HTTP 422',
    });

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('Ya existe un repositorio con ese nombre.');
    expect(alert).toHaveTextContent('Detalle de git');
    expect(alert.querySelector('pre')?.textContent).toBe('gh: HTTP 422');
    expect(screen.getByLabelText('Nombre')).toHaveValue('tienda-ocupada');
    expect(screen.getByRole('button', { name: 'Crear y subir' })).not.toBeDisabled();
  });

  it('con remotos y sin subir añade la nota de la rama base y deja Subir rama', () => {
    const first = renderDecision({
      run: projectRun(),
      targets: [origin],
      targetsLoaded: true,
    });
    expect(
      screen.getByText(
        'harness/r1 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge. Si el remoto está vacío, se subirá también main.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    renderDecision({
      run: projectRun(),
      targets: [origin],
      targetsLoaded: true,
      error: 'No se pudo subir la rama.\nfatal: rechazado',
    });
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudo subir la rama.');
    expect(
      screen.getByText(
        'harness/r1 irá a origin (https://github.com/equipo/proyecto.git). No se hace merge. Si el remoto está vacío, se subirá también main.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Subir rama' }),
    ).toBeInTheDocument();
  });
});
