import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ResultApproval from './ResultApproval.svelte';
import { makeRun } from '../test/fixtures';
import type {
  ApprovalView,
  Change,
  CheckResult,
  Reproduction,
  ResultSummary,
} from './api';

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

function makeResult(overrides: Partial<ResultSummary> = {}): ResultSummary {
  return {
    files: [
      {
        path: 'src/envio.ts',
        status: 'modified',
        oldPath: null,
        onlyAdditions: false,
        binary: false,
      },
    ],
    modifiedTests: [],
    extendedTests: [],
    checks: [
      {
        name: 'tests',
        passed: true,
        failedBefore: false,
        outputTail: '',
        durationMs: 1200,
      },
    ],
    ...overrides,
  };
}

function makeChange(overrides: Partial<Change> = {}): Change {
  return {
    id: 'cambio-1',
    title: 'Arreglar el envío',
    skipSpecs: false,
    openQuestions: [],
    tasks: [],
    ...overrides,
  };
}

function makeReproduction(
  overrides: Partial<Reproduction> = {},
): Reproduction {
  return {
    checks: [
      {
        name: 'tests',
        passed: false,
        failedBefore: false,
        outputTail: 'fallo anterior: esperaba 5 y llegó 0',
        durationMs: 100,
      },
    ],
    commit: 'abc123',
    testFiles: ['tests/envio.test.ts'],
    files: ['tests/envio.test.ts'],
    ...overrides,
  };
}

function makeView(options: {
  id?: string;
  result?: ResultSummary | null;
  patch?: string | null;
  diffReviews?: ApprovalView['run']['diffReviews'];
  tree?: string;
  reproduction?: ApprovalView['run']['reproduction'];
  change?: ApprovalView['run']['change'];
  kind?: ApprovalView['run']['kind'];
} = {}): ApprovalView {
  const id = options.id ?? 'r1';
  const run = makeRun({
    id,
    phase: { name: 'awaitingResult' },
    result: options.result === undefined ? makeResult() : options.result,
    diffReviews: options.diffReviews ?? [],
    reproduction: options.reproduction ?? null,
    change: options.change ?? null,
    kind: options.kind ?? 'change',
  });
  return {
    run,
    tree: options.tree ?? 'arbol-1',
    documents: [],
    patch:
      options.patch === undefined
        ? [
            'diff --git a/src/envio.ts b/src/envio.ts',
            '--- a/src/envio.ts',
            '+++ b/src/envio.ts',
            '@@ -1 +1 @@',
            '-const envio = 0;',
            '+const envio = 5;',
            '',
          ].join('\n')
        : options.patch,
  };
}

beforeEach(() => {
  localStorage.clear();
});

describe('ResultApproval', () => {
  it('muestra archivos, comprobaciones, diff y la explicación de lo que hace aprobar', () => {
    const view = makeView({
      result: makeResult({
        files: [
          {
            path: 'src/envio.ts',
            status: 'modified',
            oldPath: null,
            onlyAdditions: false,
            binary: false,
          },
          {
            path: 'nuevo nombre.ts',
            status: 'renamed',
            oldPath: 'viejo nombre.ts',
            onlyAdditions: false,
            binary: false,
          },
          {
            path: 'logo.png',
            status: 'added',
            oldPath: null,
            onlyAdditions: false,
            binary: true,
          },
        ],
        modifiedTests: ['tests/envio.test.ts'],
        extendedTests: ['tests/tienda.test.ts'],
        checks: [
          {
            name: 'tests',
            passed: false,
            failedBefore: true,
            outputTail: 'Fallo completo:\n  esperaba 5 y llegó 0',
            durationMs: 800,
          },
        ],
      }),
    });
    render(ResultApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.getAllByText('src/envio.ts').length).toBeGreaterThan(0);
    expect(
      screen.getByText(/viejo nombre\.ts → nuevo nombre\.ts/),
    ).toBeInTheDocument();
    expect(screen.getAllByText(/logo\.png/).length).toBeGreaterThan(0);
    expect(screen.getByText(/binario: el contenido no se puede mostrar/)).toBeInTheDocument();
    expect(screen.getByText(/Ya fallaba antes de la ejecución/)).toBeInTheDocument();
    const output = screen.getByText(/Fallo completo/);
    expect(output.tagName).toBe('PRE');
    expect(output.textContent).toContain('esperaba 5 y llegó 0');
    expect(screen.getByText('tests')).toBeInTheDocument();

    expect(screen.getByText(/const envio = 0;/)).toBeInTheDocument();
    expect(screen.getByText(/const envio = 5;/)).toBeInTheDocument();

    expect(
      screen.getByText(/No se hace push ni merge ni cambia la rama activa/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/se crea la rama harness\/r1/),
    ).toBeInTheDocument();

    const extended = screen.getByText(/tests\/tienda\.test\.ts/);
    expect(extended).toHaveClass('extended-tests');
    expect(extended.closest('.approval-actions')).toBeNull();

    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(
      within(actions).getByText(/Tests existentes modificados/),
    ).toBeInTheDocument();
    expect(within(actions).getByText('tests/envio.test.ts')).toBeInTheDocument();
    expect(
      within(actions).getByText(/su contenido no se puede mostrar/),
    ).toBeInTheDocument();
  });

  it('avisa de bloqueantes y de que no se ha verificado si no hay comprobaciones', () => {
    const view = makeView({
      result: makeResult({ checks: [] }),
      diffReviews: [
        {
          kind: 'diff',
          round: 2,
          summary: 'Revisión actual',
          findings: [
            {
              blocking: true,
              quote: 'const envio = 5',
              problem: 'Cambia una regla sin test',
              suggestion: 'Añade un test',
            },
          ],
        },
      ],
    });
    render(ResultApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(
      screen.getByText('Este resultado no se ha verificado'),
    ).toBeInTheDocument();
    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(
      within(actions).getByText('Este resultado no se ha verificado'),
    ).toBeInTheDocument();
    expect(
      within(actions).getByText(/bloqueante sin resolver/),
    ).toBeInTheDocument();
    expect(within(actions).getByText('Cambia una regla sin test')).toBeInTheDocument();
    expect(screen.getByText('Revisión actual')).toBeInTheDocument();
  });

  it('aprueba con su árbol y desactiva los botones mientras se envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<boolean>();
    const onApprove = vi.fn().mockReturnValue(pending.promise);
    render(ResultApproval, {
      view: makeView({ tree: 'arbol-resultado' }),
      onApprove,
      onRequestChanges: vi.fn(),
    });

    const approve = screen.getByRole('button', {
      name: 'Aprobar y crear la rama',
    });
    const code = screen.getByRole('button', { name: 'Ajustar el código' });
    const spec = screen.getByRole('button', {
      name: 'Cambiar lo especificado',
    });
    await user.click(approve);
    expect(onApprove).toHaveBeenCalledTimes(1);
    expect(approve).toBeDisabled();
    expect(code).toBeDisabled();
    expect(spec).toBeDisabled();

    pending.resolve(true);
    await flushMicrotasks();
    await waitFor(() => expect(approve).not.toBeDisabled());
  });

  it('gestiona los dos borradores de comentarios por ejecución y por tipo', async () => {
    const user = userEvent.setup();
    const view = makeView();
    const onRequestChanges = vi.fn().mockResolvedValue(false);
    const first = render(ResultApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    const codeField = screen.getByLabelText(
      'Comentario para ajustar el código',
    );
    const specField = screen.getByLabelText(
      'Comentario para cambiar lo especificado',
    );
    await user.type(codeField, 'Mejora el nombre');
    await user.type(specField, 'Cambia el alcance');

    const codeButton = screen.getByRole('button', { name: 'Ajustar el código' });
    const specButton = screen.getByRole('button', {
      name: 'Cambiar lo especificado',
    });
    expect(codeButton).not.toBeDisabled();
    expect(specButton).not.toBeDisabled();

    await user.click(codeButton);
    await waitFor(() =>
      expect(onRequestChanges).toHaveBeenCalledWith('code', 'Mejora el nombre'),
    );
    expect(codeField).toHaveValue('Mejora el nombre');

    first.unmount();
    const successMock = vi.fn().mockResolvedValue(true);
    const second = render(ResultApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: successMock,
    });
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');
    expect(
      screen.getByLabelText('Comentario para cambiar lo especificado'),
    ).toHaveValue('Cambia el alcance');

    await user.click(
      screen.getByRole('button', { name: 'Cambiar lo especificado' }),
    );
    await waitFor(() =>
      expect(successMock).toHaveBeenCalledWith('spec', 'Cambia el alcance'),
    );
    await waitFor(() =>
      expect(
        screen.getByLabelText('Comentario para cambiar lo especificado'),
      ).toHaveValue(''),
    );
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');

    second.unmount();
    render(ResultApproval, {
      view,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(
      screen.getByLabelText('Comentario para cambiar lo especificado'),
    ).toHaveValue('');
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('Mejora el nombre');
  });

  it('no envía comentarios en blanco', async () => {
    const user = userEvent.setup();
    const onRequestChanges = vi.fn().mockResolvedValue(true);
    render(ResultApproval, {
      view: makeView(),
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      '   ',
    );
    const codeButton = screen.getByRole('button', { name: 'Ajustar el código' });
    expect(codeButton).toBeDisabled();
    await user.click(codeButton);
    expect(
      screen.getByRole('button', { name: 'Cambiar lo especificado' }),
    ).toBeDisabled();
    expect(onRequestChanges).not.toHaveBeenCalled();
  });

  it('al tener éxito borra el borrador enviado aunque cambie la vista', async () => {
    const user = userEvent.setup();
    const viewA = makeView({ id: 'r1' });
    const viewB = makeView({ id: 'r2' });
    const pending = deferred<boolean>();
    const onRequestChanges = vi.fn().mockReturnValue(pending.promise);
    const rendered = render(ResultApproval, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges,
    });

    await user.type(
      screen.getByLabelText('Comentario para ajustar el código'),
      'Código de A',
    );
    await user.click(screen.getByRole('button', { name: 'Ajustar el código' }));
    expect(onRequestChanges).toHaveBeenCalledWith('code', 'Código de A');

    await rendered.rerender({
      view: viewB,
      onApprove: vi.fn(),
      onRequestChanges,
    });
    const fieldB = screen.getByLabelText(
      'Comentario para ajustar el código',
    );
    expect(fieldB).toHaveValue('');

    pending.resolve(true);
    await flushMicrotasks();
    expect(fieldB).toHaveValue('');

    rendered.unmount();
    render(ResultApproval, {
      view: viewA,
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(
      screen.getByLabelText('Comentario para ajustar el código'),
    ).toHaveValue('');
  });

  it('muestra la evidencia de reproducción con la salida anterior y el estado final', () => {
    render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange(),
        reproduction: makeReproduction(),
        result: makeResult({
          checks: [
            {
              name: 'tests',
              passed: true,
              failedBefore: false,
              outputTail: '',
              durationMs: 1200,
            },
          ],
        }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(
      screen.getByRole('heading', { name: 'Reproducción' }),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Antes del arreglo fallaba «tests»:'),
    ).toBeInTheDocument();
    const output = screen.getByText('fallo anterior: esperaba 5 y llegó 0');
    expect(output.tagName).toBe('PRE');
    expect(output.closest('details')).not.toBeNull();
    expect(screen.getByText(/Ahora: Correcta/)).toBeInTheDocument();
  });

  it('destaca que el test cambió después de reproducir el bug', () => {
    render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange(),
        reproduction: makeReproduction(),
        result: makeResult({ reproductionChanged: true }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(
      screen.getByText(
        'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Antes del arreglo fallaba «tests»:'),
    ).not.toBeInTheDocument();
  });

  it('avisa cuando el test está dentro de un archivo de código', () => {
    render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange(),
        reproduction: makeReproduction({ testFiles: [] }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(
      screen.getByText(
        'El test está dentro de un archivo de código: comprueba en el diff que el arreglo no lo cambia.',
      ),
    ).toBeInTheDocument();
  });

  it('avisa junto al botón cuando no hay reproducción, con su motivo', () => {
    render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange({
          noReproductionReason: 'No se puede automatizar este defecto visual.',
        }),
        reproduction: null,
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    const actions = document.querySelector('.approval-actions') as HTMLElement;
    expect(
      within(actions).getByText(
        'No hay un test que demuestre el arreglo: No se puede automatizar este defecto visual.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Reproducción' }),
    ).not.toBeInTheDocument();
  });

  it('pinta como texto el HTML de la evidencia de reproducción y del motivo', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const first = render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange(),
        reproduction: makeReproduction({
          checks: [
            {
              name: `check ${payload}`,
              passed: false,
              failedBefore: false,
              outputTail: `salida ${payload}`,
              durationMs: 1,
            },
          ],
          testFiles: [`tests/${payload}.test.ts`],
        }),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(document.body.textContent).toContain(`check ${payload}`);
    expect(document.body.textContent).toContain(`salida ${payload}`);
    expect(document.querySelector('img')).toBeNull();
    first.unmount();

    render(ResultApproval, {
      view: makeView({
        kind: 'bug',
        change: makeChange({ noReproductionReason: `Motivo ${payload}` }),
        reproduction: null,
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });
    expect(document.body.textContent).toContain(`Motivo ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });

  it('tolera un resultado antiguo sin campos nuevos', () => {
    const view = makeView();
    const oldRun = { ...view.run } as Record<string, unknown>;
    delete oldRun.kind;
    delete oldRun.reproduction;
    delete oldRun.change;
    render(ResultApproval, {
      view: {
        ...view,
        run: oldRun as unknown as ApprovalView['run'],
      },
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(screen.getByText('Resultado')).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Reproducción' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/No hay un test que demuestre el arreglo/),
    ).not.toBeInTheDocument();
  });

  it('pinta como texto el HTML de archivos, comprobaciones y diff', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const checks: CheckResult[] = [
      {
        name: `check ${payload}`,
        passed: false,
        failedBefore: false,
        outputTail: `salida ${payload}`,
        durationMs: 1,
      },
    ];
    render(ResultApproval, {
      view: makeView({
        result: makeResult({
          files: [
            {
              path: `src/${payload}.ts`,
              status: 'modified',
              oldPath: null,
              onlyAdditions: false,
              binary: false,
            },
          ],
          checks,
        }),
        patch: [
          `diff --git a/${payload}.ts b/${payload}.ts`,
          `--- a/${payload}.ts`,
          `+++ b/${payload}.ts`,
          '@@ -1 +1 @@',
          '-a',
          `+${payload}`,
          '',
        ].join('\n'),
      }),
      onApprove: vi.fn(),
      onRequestChanges: vi.fn(),
    });

    expect(document.querySelector('img')).toBeNull();
    expect(
      screen.getAllByText(new RegExp('img src=x onerror')).length,
    ).toBeGreaterThan(0);
  });
});
