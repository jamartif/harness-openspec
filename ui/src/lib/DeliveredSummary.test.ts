import { describe, expect, it } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import DeliveredSummary from './DeliveredSummary.svelte';
import { makeConfig, makeRun } from '../test/fixtures';

function deliveredRun(overrides: Parameters<typeof makeRun>[0] = {}) {
  return makeRun({
    id: 'r1',
    phase: { name: 'delivered' },
    project: makeConfig({
      repo: "/tmp/mi proyecto's",
      baseBranch: 'main',
    }),
    result: {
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
      ],
      modifiedTests: [],
      extendedTests: [],
      checks: [],
    },
    calls: [
      {
        role: 'drafter',
        choice: { cli: 'claude', model: 'claude-opus-5-6' },
        usage: { costUsd: 0.0042, inputTokens: 100, outputTokens: null },
        durationMs: 1200,
        ok: true,
      },
      {
        role: 'implementer',
        choice: { cli: 'opencode', model: 'modelo-x' },
        usage: { costUsd: null, inputTokens: null, outputTokens: 50 },
        durationMs: 800,
        ok: false,
      },
    ],
    ...overrides,
  });
}

const commandsText =
  "git -C '/tmp/mi proyecto'\\''s' switch harness/r1\n" +
  "git -C '/tmp/mi proyecto'\\''s' log --oneline main..harness/r1\n" +
  "git -C '/tmp/mi proyecto'\\''s' diff main...harness/r1";

describe('DeliveredSummary', () => {
  it('muestra rama, órdenes, archivos y uso en tabla con total y coste desconocido', async () => {
    render(DeliveredSummary, {
      run: deliveredRun(),
      commandsText,
      copyError: null,
    });

    expect(
      screen.getByRole('heading', { name: 'La rama está en tu repositorio' }),
    ).toBeInTheDocument();
    expect(screen.getByText('harness/r1')).toBeInTheDocument();
    expect(
      screen.getByText(/La rama activa y los archivos del repositorio no han cambiado/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Nada se sube ni se fusiona sin que lo pidas\./),
    ).toBeInTheDocument();
    expect(screen.queryByText(/No se hace push ni merge/)).not.toBeInTheDocument();
    expect(document.querySelector('pre.commands')?.textContent).toBe(commandsText);

    expect(screen.getByText('src/envio.ts')).toBeInTheDocument();
    expect(screen.getByText(/renombrado desde viejo\.ts/)).toBeInTheDocument();
    expect(screen.queryByText(/→/)).not.toBeInTheDocument();

    const table = screen.getByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(rows).toHaveLength(3);
    expect(rows[1]).toHaveTextContent('Redactar');
    expect(rows[1]).toHaveTextContent('claude-opus-5-6');
    expect(rows[1]).toHaveTextContent('1 s');
    expect(rows[1]).toHaveTextContent('100');
    expect(rows[1]).toHaveTextContent('desconocido');
    expect(rows[1]).toHaveTextContent('0,0042 USD');
    expect(rows[2]).toHaveTextContent('No terminada');
    expect(
      screen.getByText('Coste total: 0,0042 USD (1 llamada sin coste informado)'),
    ).toBeInTheDocument();
  });

  it('separa los miles en los tokens de entrada y salida', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        calls: [
          {
            role: 'drafter',
            choice: { cli: 'claude', model: 'claude-opus-5-6' },
            usage: { costUsd: null, inputTokens: 1234567, outputTokens: 4321 },
            durationMs: 100,
            ok: true,
          },
        ],
      }),
      commandsText,
    });
    expect(screen.getByText('1.234.567')).toBeInTheDocument();
    expect(screen.getByText('4.321')).toBeInTheDocument();
  });

  it('muestra el nombre de la CLI y el modelo respondido solo si hay valor', () => {
    const usage = {
      costUsd: null,
      inputTokens: null,
      outputTokens: null,
    };
    render(DeliveredSummary, {
      run: deliveredRun({
        calls: [
          {
            role: 'drafter',
            choice: { cli: 'claude', model: 'claude-opus-5-6' },
            usage,
            durationMs: 100,
            ok: true,
          },
          {
            role: 'reviewer',
            choice: { cli: 'codex', model: 'gpt-5.2-codex' },
            usage: { ...usage, model: null },
            durationMs: 100,
            ok: true,
          },
          {
            role: 'implementer',
            choice: { cli: 'copilot', model: 'auto' },
            usage: { ...usage, model: '' },
            durationMs: 100,
            ok: true,
          },
          {
            role: 'drafter',
            choice: { cli: 'opencode', model: 'auto' },
            usage: { ...usage, model: 'gpt-6-luna' },
            durationMs: 100,
            ok: true,
          },
        ],
      }),
      commandsText,
      copyError: null,
    });

    const table = screen.getByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(within(rows[1]).getAllByRole('cell')[0]).toHaveTextContent('Claude');
    expect(within(rows[1]).getAllByRole('cell')[1]).toHaveTextContent(
      'claude-opus-5-6',
    );
    expect(within(rows[1]).getAllByRole('cell')[1]).not.toHaveTextContent('(');
    expect(within(rows[2]).getAllByRole('cell')[0]).toHaveTextContent('Codex');
    expect(within(rows[2]).getAllByRole('cell')[1]).toHaveTextContent(
      'gpt-5.2-codex',
    );
    expect(within(rows[2]).getAllByRole('cell')[1]).not.toHaveTextContent('(');
    expect(within(rows[3]).getAllByRole('cell')[0]).toHaveTextContent(
      'GitHub Copilot',
    );
    expect(within(rows[3]).getAllByRole('cell')[1]).toHaveTextContent('auto');
    expect(within(rows[3]).getAllByRole('cell')[1]).not.toHaveTextContent('(');
    expect(within(rows[4]).getAllByRole('cell')[0]).toHaveTextContent('OpenCode');
    expect(within(rows[4]).getAllByRole('cell')[1]).toHaveTextContent(
      'auto (gpt-6-luna)',
    );
  });

  it('indica el remoto cuando la rama ya se subió', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        pushed: {
          remote: 'origin',
          commit: 'abc123',
          at: '2026-12-24T10:00:00Z',
          links: null,
        },
      }),
      commandsText,
    });

    expect(
      screen.getByText(/La rama está también en origin\./),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/Nada se sube ni se fusiona sin que lo pidas/),
    ).not.toBeInTheDocument();
  });

  it('muestra el fallo al copiar y la evidencia de reproducción', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        kind: 'bug',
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
          commit: 'abc123',
          testFiles: ['tests/envio.test.ts'],
          files: ['tests/envio.test.ts'],
        },
        result: {
          files: [],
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
        },
      }),
      commandsText,
      copyError: 'No se pudieron copiar.',
    });
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudieron copiar.');
    expect(
      screen.getByRole('heading', { name: 'La prueba de que está arreglado' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Antes fallaba')).toBeInTheDocument();
    const proof = screen
      .getByRole('heading', { name: 'La prueba de que está arreglado' })
      .closest('section')!;
    expect(within(proof).getByText('Correcta')).toBeInTheDocument();
  });
});

describe('DeliveredSummary: intentos', () => {
  const choice = { cli: 'claude' as const, model: 'claude-sonnet-5-6' };
  const record = (attempt: number, passed: boolean, escalated = false) => ({
    choice,
    implementer: choice,
    attempt,
    passed,
    escalated,
  });
  // Una a la primera, otra con refuerzo y otra que pasa tras un reintento.
  const attempts = [
    record(1, true),
    record(1, false),
    record(2, false),
    record(3, true, true),
    record(1, false),
    record(1, true),
  ];

  it('cuenta las tareas a la primera y con refuerzo', () => {
    render(DeliveredSummary, {
      run: deliveredRun({ attempts, attemptsComplete: true }),
      commandsText,
    });

    expect(
      screen.getByText(
        '1 de 3 tareas a la primera, 1 con el modelo de refuerzo',
      ),
    ).toBeInTheDocument();
  });

  it.each([
    { attempts, attemptsComplete: false },
    { attemptsComplete: true },
  ])('no dice nada sin intentos completos', (overrides) => {
    render(DeliveredSummary, { run: deliveredRun(overrides), commandsText });

    expect(screen.queryByText(/a la primera/)).not.toBeInTheDocument();
  });
});

describe('DeliveredSummary: skills', () => {
  it('dice qué skills se usaron y para qué función', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        skills: [
          {
            id: 'claude:diseno',
            name: 'Diseño',
            origin: { kind: 'claude', label: 'Claude' },
            hash: 'h1',
            roles: ['drafter', 'reviewer'],
            includeDocuments: false,
          },
        ],
      }),
      commandsText,
    });

    expect(
      screen.getByRole('heading', { level: 3, name: 'Skills' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Diseño')).toBeInTheDocument();
    expect(screen.getByText('para redactar y revisar')).toBeInTheDocument();
  });

  it('no muestra el bloque si la ejecución antigua no tiene skills', () => {
    render(DeliveredSummary, { run: deliveredRun(), commandsText });
    expect(
      screen.queryByRole('heading', { level: 3, name: 'Skills' }),
    ).not.toBeInTheDocument();
  });

  it('una skill sin funciones dice que es solo para agentes', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        skills: [
          {
            id: 'own:libre',
            name: 'Libre',
            origin: { kind: 'own', label: 'Tuya' },
            hash: 'h1',
            roles: [],
            includeDocuments: false,
          },
        ],
      }),
      commandsText,
    });

    expect(screen.getByText('Libre')).toBeInTheDocument();
    expect(screen.getByText('solo para agentes')).toBeInTheDocument();
  });
});

describe('DeliveredSummary: agentes', () => {
  const agents = [
    {
      id: 'g1',
      name: 'UI',
      kind: 'implementer' as const,
      paths: ['ui/'],
      stages: [],
      choice: null,
      skills: [],
      hash: 'h1',
    },
    {
      id: 'g2',
      name: 'Seguridad',
      kind: 'reviewer' as const,
      paths: [],
      stages: ['diff' as const],
      choice: null,
      skills: [],
      hash: 'h2',
    },
  ];

  it('enumera los agentes y lo que hacen, y el agente de cada llamada', () => {
    render(DeliveredSummary, {
      run: deliveredRun({
        agents,
        calls: [
          {
            role: 'implementer',
            agent: 'UI',
            choice: { cli: 'claude', model: 'claude-sonnet-5-6' },
            usage: { costUsd: null, inputTokens: null, outputTokens: null },
            durationMs: 100,
            ok: true,
          },
        ],
      }),
      commandsText,
    });

    const section = screen
      .getByRole('heading', { level: 3, name: 'Agentes' })
      .closest('section')!;
    expect(within(section).getByText('UI')).toBeInTheDocument();
    expect(
      within(section).getByText('Implementa las tareas que toquen ui/'),
    ).toBeInTheDocument();
    expect(within(section).getByText('Seguridad')).toBeInTheDocument();
    expect(within(section).getByText('Revisa el resultado')).toBeInTheDocument();
    expect(screen.getByRole('table')).toHaveTextContent('Implementar · UI');
  });

  it('con una ejecución antigua sin agentes no muestra el bloque', () => {
    render(DeliveredSummary, { run: deliveredRun(), commandsText });
    expect(
      screen.queryByRole('heading', { level: 3, name: 'Agentes' }),
    ).not.toBeInTheDocument();
  });

  it('en un proyecto nuevo avisa de que la rama base sigue casi vacía tras fusionar', () => {
    const first = render(DeliveredSummary, {
      run: deliveredRun({
        kind: 'project',
        project: makeConfig({ repo: '/tmp/proyecto', baseBranch: 'main' }),
      }),
      commandsText,
    });
    expect(
      screen.getByText(
        'Hasta que fusiones la pull request, tu rama main sigue casi vacía. Después de fusionarla, actualízala con git pull antes de pedir más cambios; o pide el siguiente partiendo de esta rama.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    render(DeliveredSummary, { run: deliveredRun(), commandsText });
    expect(
      screen.queryByText(/sigue casi vacía/),
    ).not.toBeInTheDocument();
  });
});
