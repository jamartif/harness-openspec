import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ResultSummary from './ResultSummary.svelte';
import ReproductionEvidence from './ReproductionEvidence.svelte';
import { makeRun } from '../test/fixtures';
import type {
  ApprovalView,
  ResultSummary as Result,
  SpecChange,
} from './api';

function makeChange(overrides: Partial<NonNullable<ApprovalView['run']['change']>> = {}) {
  return {
    id: 'cambio-1',
    title: 'Arreglar el envío',
    skipSpecs: false,
    openQuestions: [],
    tasks: [],
    ...overrides,
  };
}

function makeResult(overrides: Partial<Result> = {}): Result {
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

function makeView(options: {
  result?: Result | null;
  patch?: string | null;
  change?: ApprovalView['run']['change'];
  kind?: ApprovalView['run']['kind'];
  reproduction?: ApprovalView['run']['reproduction'];
  diffReviews?: ApprovalView['run']['diffReviews'];
  specChanges?: SpecChange[];
} = {}): ApprovalView {
  return {
    ...(options.specChanges !== undefined
      ? { specChanges: options.specChanges }
      : {}),
    run: makeRun({
      id: 'r1',
      phase: { name: 'awaitingResult' },
      kind: options.kind ?? 'change',
      change: options.change === undefined ? makeChange() : options.change,
      result: options.result === undefined ? makeResult() : options.result,
      reproduction: options.reproduction ?? null,
      diffReviews: options.diffReviews ?? [],
    }),
    tree: 'arbol',
    documents: [],
    patch:
      options.patch === undefined
        ? [
            'diff --git a/src/envio.ts b/src/envio.ts',
            '--- a/src/envio.ts',
            '+++ b/src/envio.ts',
            '@@ -1,2 +1,3 @@',
            '-vieja',
            '+nueva',
            '+otra',
            ' línea',
            '',
          ].join('\n')
        : options.patch,
  };
}

describe('ResultSummary', () => {
  it('un resultado con tareas no dice que el código queda igual', () => {
    const view = makeView({
      change: makeChange({
        tasks: [
          {
            title: 'Cambiar el límite',
            instructions: '',
            files: [],
            commit: 'abc',
            lastFailure: null,
          },
        ],
      }),
    });
    render(ResultSummary, { view });

    expect(
      screen.queryByText(/Solo cambian las especificaciones/),
    ).not.toBeInTheDocument();
  });

  it('un resultado sin tareas dice que solo cambian las especificaciones', () => {
    const view = makeView({
      change: makeChange({ tasks: [] }),
      result: makeResult({
        files: [
          {
            path: 'openspec/changes/envio/specs/cesta/spec.md',
            status: 'added',
            oldPath: null,
            onlyAdditions: true,
            binary: false,
          },
        ],
      }),
      patch: null,
    });
    render(ResultSummary, { view });

    expect(
      screen.getByText(
        'Solo cambian las especificaciones; el código queda igual.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Pasa la única comprobación.'),
    ).toBeInTheDocument();
  });

  it('resume comprobaciones y revisión, lo aprobado, ajustes posteriores y archivos con sus líneas', async () => {
    const user = userEvent.setup();
    const onOpenFile = vi.fn();
    const view = makeView({
      change: makeChange({
        overview: { why: 'Mejorar', what: 'Se acepta la barra final.' },
        tasks: [
          {
            title: 'Calcular envío',
            instructions: '',
            files: [],
            commit: 'a',
            lastFailure: null,
          },
          {
            title: 'Ajuste pedido',
            instructions: '',
            files: [],
            commit: 'b',
            lastFailure: null,
          },
          {
            title: 'Corregir la revisión',
            instructions: '',
            files: [],
            commit: 'c',
            lastFailure: null,
          },
        ],
      }),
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
            path: 'nuevo.ts',
            status: 'renamed',
            oldPath: 'viejo.ts',
            onlyAdditions: false,
            binary: false,
          },
          {
            path: 'test.ts',
            status: 'added',
            oldPath: null,
            onlyAdditions: true,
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
        extendedTests: ['tests/tienda.test.ts'],
        checks: [
          {
            name: 'tests',
            passed: true,
            failedBefore: false,
            outputTail: '',
            durationMs: 10,
          },
          {
            name: 'lint',
            passed: false,
            failedBefore: true,
            outputTail: 'fallo',
            durationMs: 5,
          },
        ],
      }),
      patch: [
        'diff --git a/src/envio.ts b/src/envio.ts',
        '--- a/src/envio.ts',
        '+++ b/src/envio.ts',
        '@@ -1,2 +1,3 @@',
        '-vieja',
        '+nueva',
        '+otra',
        ' línea',
        'diff --git a/viejo.ts b/nuevo.ts',
        'similarity index 90%',
        'rename from viejo.ts',
        'rename to nuevo.ts',
        'diff --git a/test.ts b/test.ts',
        'new file mode 100644',
        '--- /dev/null',
        '+++ b/test.ts',
        '@@ -0,0 +1 @@',
        '+test',
        'diff --git a/logo.png b/logo.png',
        'new file mode 100644',
        'Binary files /dev/null and b/logo.png differ',
        '',
      ].join('\n'),
      diffReviews: [
        {
          kind: 'diff',
          round: 2,
          summary: 'Revisión',
          findings: [
            {
              blocking: true,
              quote: 'cita',
              problem: 'problema uno',
              suggestion: '',
            },
            {
              blocking: true,
              quote: 'cita',
              problem: 'problema dos',
              suggestion: '',
            },
            {
              blocking: false,
              quote: 'cita',
              problem: 'problema tres',
              suggestion: '',
            },
          ],
        },
      ],
    });

    render(ResultSummary, { view, onOpenFile });

    expect(
      screen.getByText(/Pasa 1 de las 2 comprobaciones\./),
    ).toBeInTheDocument();
    expect(screen.getByText('lint').tagName).toBe('CODE');
    expect(screen.getByText(/ya fallaba antes de empezar/)).toBeInTheDocument();
    expect(
      screen.getByText(/La revisión ha encontrado 3 problemas, 2 de ellos bloqueantes\./),
    ).toBeInTheDocument();

    expect(screen.getByRole('heading', { name: 'Qué se aprobó' })).toBeInTheDocument();
    expect(screen.getByText('Se acepta la barra final.')).toBeInTheDocument();

    const adjustments = screen
      .getByRole('heading', { name: 'Ajustes posteriores' })
      .closest('section')!;
    expect(within(adjustments).getByText('Ajuste pedido')).toBeInTheDocument();
    expect(within(adjustments).getByText('Corregir la revisión')).toBeInTheDocument();
    expect(within(adjustments).queryByText('Calcular envío')).not.toBeInTheDocument();

    expect(screen.getByText('src/envio.ts')).toBeInTheDocument();
    expect(screen.getByText('+2')).toBeInTheDocument();
    expect(screen.getByText('−1')).toBeInTheDocument();
    expect(screen.getByText('renombrado desde viejo.ts')).toBeInTheDocument();
    expect(screen.getByText('solo añade líneas')).toBeInTheDocument();
    expect(screen.getByText(/^binario/)).toBeInTheDocument();
    expect(screen.queryByText(/→/)).not.toBeInTheDocument();

    const extended = screen.getByText(/tests\/tienda\.test\.ts/);
    expect(extended).toHaveClass('extended-tests');
    expect(extended).toHaveClass('muted');

    await user.click(screen.getByRole('button', { name: /src\/envio\.ts/ }));
    expect(onOpenFile).toHaveBeenCalledWith('src/envio.ts');
  });

  it('no cuenta los hallazgos descartados en el recuento de la revisión', () => {
    render(ResultSummary, {
      view: makeView({
        diffReviews: [
          {
            kind: 'diff',
            round: 1,
            summary: 'Revisión',
            findings: [
              {
                blocking: true,
                quote: 'cita',
                problem: 'problema bloqueante descartado',
                suggestion: '',
                dismissed: true,
              },
              {
                blocking: false,
                quote: 'otra cita',
                problem: 'problema menor activo',
                suggestion: '',
              },
            ],
          },
        ],
      }),
    });

    expect(
      screen.getByText(/La revisión ha encontrado un problema menor\./),
    ).toBeInTheDocument();
  });

  it('con revisión sin problemas y todas las comprobaciones correctas lo dice', () => {
    render(ResultSummary, {
      view: makeView({
        result: makeResult({
          checks: [
            { name: 'a', passed: true, failedBefore: false, outputTail: '', durationMs: 1 },
            { name: 'b', passed: true, failedBefore: false, outputTail: '', durationMs: 1 },
          ],
        }),
        diffReviews: [
          { kind: 'diff', round: 1, summary: 'Bien', findings: [] },
        ],
      }),
    });
    expect(screen.getByText(/Pasan las 2 comprobaciones\./)).toBeInTheDocument();
    expect(
      screen.getByText(/La revisión no ha encontrado problemas\./),
    ).toBeInTheDocument();
  });

  it('tolera un resultado antiguo sin resumen ni campos nuevos', () => {
    render(ResultSummary, {
      view: makeView({
        result: null,
        change: makeChange(),
        patch: null,
      }),
    });
    expect(
      screen.getByText('La ejecución no tiene resumen de resultado.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Qué se aprobó' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'Ajustes posteriores' }),
    ).not.toBeInTheDocument();
  });

  it('muestra la prueba de reproducción con las columnas de antes y ahora', () => {
    const view = makeView({
      kind: 'bug',
      change: makeChange(),
      reproduction: {
        checks: [
          {
            name: 'tests',
            passed: false,
            failedBefore: false,
            outputTail: 'fallo anterior: esperaba 5 y llegó 0',
            durationMs: 100,
          },
        ],
        commit: 'abc',
        testFiles: ['tests/envio.test.ts'],
        files: ['tests/envio.test.ts'],
      },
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
    });
    render(ResultSummary, { view });
    expect(
      screen.getByRole('heading', { name: 'La prueba de que está arreglado' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Antes fallaba')).toBeInTheDocument();
    expect(screen.getByText('Ahora pasa')).toBeInTheDocument();
    expect(screen.getByText('Correcta')).toBeInTheDocument();
  });

  it('dice Ahora y lo explica si alguna comprobación final no pasa', () => {
    render(ReproductionEvidence, {
      reproduction: {
        checks: [
          {
            name: 'tests',
            passed: false,
            failedBefore: false,
            outputTail: 'fallo',
            durationMs: 10,
          },
        ],
        commit: 'abc',
        testFiles: ['tests/a.test.ts'],
        files: [],
      },
      resultChecks: [
        {
          name: 'tests',
          passed: false,
          failedBefore: false,
          outputTail: 'fallo final',
          durationMs: 10,
        },
      ],
    });
    expect(screen.getByText('Ahora')).toBeInTheDocument();
    expect(screen.queryByText('Ahora pasa')).not.toBeInTheDocument();
    expect(screen.getByText('Alguna comprobación no pasa.')).toBeInTheDocument();
    expect(screen.getByText('Fallida')).toBeInTheDocument();
  });

  it('muestra qué cambia en las especificaciones después de Qué se aprobó', () => {
    const view = makeView({
      change: makeChange({
        overview: { why: 'Mejorar', what: 'Se acepta el envío gratis.' },
      }),
      specChanges: [
        {
          capability: 'cesta',
          requirement: 'Envío gratis',
          kind: 'modified',
          before: 'El envío es gratis desde 50 €.',
          after: 'El envío es gratis desde 40 €.',
        },
      ],
    });
    render(ResultSummary, { view });

    const approved = screen.getByRole('heading', { name: 'Qué se aprobó' });
    const changesHeading = screen.getByRole('heading', {
      name: 'Qué cambia en las especificaciones',
    });
    expect(
      (approved.compareDocumentPosition(changesHeading) &
        Node.DOCUMENT_POSITION_FOLLOWING) !==
        0,
    ).toBe(true);
    expect(screen.getByText('Envío gratis')).toBeInTheDocument();
  });

  it('una respuesta sin specChanges no muestra qué cambia en las especificaciones', () => {
    const view = makeView();
    expect('specChanges' in view).toBe(false);
    render(ResultSummary, { view });
    expect(
      screen.queryByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).not.toBeInTheDocument();
  });

  it('pinta el HTML de los archivos y de lo aprobado como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(ResultSummary, {
      view: makeView({
        change: makeChange({
          overview: { why: 'x', what: `Plan ${payload}` },
        }),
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
        }),
      }),
    });
    expect(document.body.textContent).toContain(`Plan ${payload}`);
    expect(document.body.textContent).toContain(`src/${payload}.ts`);
    expect(document.querySelector('img')).toBeNull();
  });
});
