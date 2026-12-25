import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet } from 'svelte';
import DeliveredDecision from './DeliveredDecision.svelte';
import type {
  PullRequestDraft,
  PullRequestInfo,
  Remote,
  Run,
} from './api';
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
