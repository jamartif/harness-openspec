import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet } from 'svelte';
import DeliveredDecision from './DeliveredDecision.svelte';
import type { Remote, Run } from './api';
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

  it('subida muestra Rama subida, el remoto y los enlaces cuando existen', async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn().mockResolvedValue(undefined);
    const run = deliveredRun({
      pushed: {
        remote: 'origin',
        commit: 'abc123',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://github.com/equipo/proyecto/tree/harness/r1',
          pullRequest:
            'https://github.com/equipo/proyecto/compare/main...harness/r1?expand=1',
        },
      },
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
