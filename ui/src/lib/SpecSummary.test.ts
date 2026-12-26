import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import SpecSummary from './SpecSummary.svelte';
import { makeConfig, makeRun } from '../test/fixtures';
import type { Change, Knowledge, SpecChange } from './api';

function makeChange(overrides: Partial<Change> = {}): Change {
  return {
    id: 'cambio-1',
    title: 'Añadir envío gratis',
    skipSpecs: false,
    openQuestions: [],
    tasks: [
      {
        title: 'Calcular el envío',
        instructions: 'Instrucciones',
        files: [],
        commit: null,
        lastFailure: null,
      },
    ],
    ...overrides,
  };
}

function isBefore(first: HTMLElement, second: HTMLElement): boolean {
  return (
    (first.compareDocumentPosition(second) &
      Node.DOCUMENT_POSITION_FOLLOWING) !==
    0
  );
}

describe('SpecSummary', () => {
  it('en un bug con resumen muestra ocurre, esperado, por qué con la causa plegable y qué se hará', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'bug',
        change: makeChange({
          diagnosis: {
            observed: 'El envío sale gratis.',
            expected: 'El envío cuesta 5 €.',
            cause: 'La condición está invertida en `stage`.',
          },
          overview: {
            why: 'Porque la condición está al revés.',
            what: 'Se invierte la condición y el resto sigue igual.',
          },
        }),
      }),
    });

    const headings = screen.getAllByRole('heading').map((heading) => heading.textContent);
    expect(headings).toEqual([
      'Qué ocurre',
      'Qué debería ocurrir',
      'Por qué',
      'Qué se va a hacer',
    ]);
    const observed = screen.getByRole('heading', { name: 'Qué ocurre' });
    const expected = screen.getByRole('heading', { name: 'Qué debería ocurrir' });
    const why = screen.getByRole('heading', { name: 'Por qué' });
    const what = screen.getByRole('heading', { name: 'Qué se va a hacer' });
    expect(isBefore(observed, expected)).toBe(true);
    expect(isBefore(expected, why)).toBe(true);
    expect(isBefore(why, what)).toBe(true);

    expect(screen.getByText('El envío sale gratis.')).toBeInTheDocument();
    expect(screen.getByText('El envío cuesta 5 €.')).toBeInTheDocument();
    expect(screen.getByText('Porque la condición está al revés.')).toBeInTheDocument();
    expect(screen.getByText('Se invierte la condición y el resto sigue igual.')).toBeInTheDocument();

    const details = screen.getByText('La causa en el código').closest('details')!;
    expect(details).not.toHaveAttribute('open');
    expect(within(details).getByText('stage').tagName).toBe('CODE');
    expect(details.textContent).toContain('La condición está invertida');
  });

  it('en un bug sin resumen muestra la causa y los títulos de las tareas', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'bug',
        change: makeChange({
          diagnosis: {
            observed: 'Falla.',
            expected: 'Funciona.',
            cause: 'La causa directa.',
          },
          tasks: [
            {
              title: 'Tarea uno',
              instructions: '',
              files: [],
              commit: null,
              lastFailure: null,
            },
            {
              title: 'Tarea dos',
              instructions: '',
              files: [],
              commit: null,
              lastFailure: null,
            },
          ],
        }),
      }),
    });

    expect(screen.getByRole('heading', { name: 'Qué ocurre' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Qué debería ocurrir' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Por qué' })).toBeInTheDocument();
    expect(screen.getByText('La causa directa.')).toBeInTheDocument();
    expect(screen.queryByText('La causa en el código')).not.toBeInTheDocument();
    expect(screen.getByText('Tarea uno')).toBeInTheDocument();
    expect(screen.getByText('Tarea dos')).toBeInTheDocument();
  });

  it('en un cambio con resumen muestra para qué y qué se va a hacer', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          overview: {
            why: 'Para ahorrar en los pedidos grandes.',
            what: 'Se añade el envío gratis desde 50 €.',
          },
        }),
      }),
    });
    expect(screen.getByRole('heading', { name: 'Para qué' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Qué se va a hacer' })).toBeInTheDocument();
    expect(screen.getByText('Para ahorrar en los pedidos grandes.')).toBeInTheDocument();
    expect(screen.getByText('Se añade el envío gratis desde 50 €.')).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Por qué' })).not.toBeInTheDocument();
  });

  it('en un cambio sin resumen muestra proposal.md con formato', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(SpecSummary, {
      run: makeRun({ kind: 'change', change: makeChange() }),
      documents: [
        {
          path: 'proposal.md',
          content: `# Propuesta\nTexto con **negrita** ${payload}`,
        },
      ],
    });
    expect(screen.getByRole('heading', { name: 'Propuesta' })).toBeInTheDocument();
    expect(screen.getByText('negrita').tagName).toBe('STRONG');
    expect(document.body.textContent).toContain(payload);
    expect(document.body.textContent).not.toContain('# Propuesta');
    expect(document.querySelector('img')).toBeNull();
  });

  it('en un cambio sin resumen ni proposal.md muestra los títulos de las tareas', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          tasks: [
            {
              title: 'Solo una tarea',
              instructions: '',
              files: [],
              commit: null,
              lastFailure: null,
            },
          ],
        }),
      }),
      documents: [],
    });
    expect(screen.getByRole('heading', { name: 'Qué se va a hacer' })).toBeInTheDocument();
    expect(screen.getByText('Solo una tarea')).toBeInTheDocument();
  });

  it('sin change usa proposal.md si existe o lo avisa si no hay nada', () => {
    const first = render(SpecSummary, {
      run: makeRun({ change: null }),
      documents: [{ path: 'proposal.md', content: '# Propuesta suelta' }],
    });
    expect(screen.getByRole('heading', { name: 'Propuesta suelta' })).toBeInTheDocument();
    first.unmount();

    render(SpecSummary, {
      run: makeRun({ phase: { name: 'awaitingSpec' }, change: null }),
      documents: [],
    });
    expect(screen.getByText('La propuesta no tiene datos guardados.')).toBeInTheDocument();
  });

  it('muestra las suposiciones con su recuento y su línea lateral', () => {
    const first = render(SpecSummary, {
      run: makeRun({
        change: makeChange({ openQuestions: ['Una duda.'] }),
      }),
    });
    expect(screen.getByText('He supuesto una cosa')).toBeInTheDocument();
    expect(screen.getByText('Una duda.').closest('.assumption')).not.toBeNull();
    first.unmount();

    render(SpecSummary, {
      run: makeRun({
        change: makeChange({
          openQuestions: ['Primera **duda**.', 'Segunda duda.'],
        }),
      }),
    });
    expect(screen.getByText('He supuesto 2 cosas')).toBeInTheDocument();
    expect(screen.getByText('duda').tagName).toBe('STRONG');
  });

  it('tolera campos antiguos ausentes y pinta el HTML como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const oldChange = {
      id: 'cambio-1',
      title: 'Viejo',
      skipSpecs: false,
      tasks: [],
      openQuestions: [`Duda ${payload}`],
      overview: { why: `Motivo ${payload}`, what: `Plan ${payload}` },
    } as unknown as Change;
    render(SpecSummary, {
      run: makeRun({ kind: 'change', change: oldChange }),
    });
    expect(screen.getByText(`Motivo ${payload}`)).toBeInTheDocument();
    expect(document.body.textContent).toContain(`Duda ${payload}`);
    expect(document.body.textContent).toContain(`Plan ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });

  it('muestra las fuentes con y sin sección o página, oculta las que no tienen fragmento y pinta el fragmento como texto plano', () => {
    const textWithHtml =
      'Primera línea con <script>alert("x")</script>\nSegunda línea con **no** es Markdown';
    const knowledge: Knowledge = {
      feedback: null,
      files: 2,
      unreadable: [],
      queries: ['envío'],
      fragments: [
        {
          id: 'D1',
          path: 'docs/ipc.md',
          section: 'Ajustes > Remotos',
          page: 3,
          text: textWithHtml,
        },
        {
          id: 'D2',
          path: 'notas.txt',
          section: null,
          page: null,
          text: 'Texto sin sección ni página',
        },
      ],
    };
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge,
        change: makeChange({
          overview: {
            why: 'Para documentar.',
            what: 'Se añade el protocolo.',
          },
          sources: [
            { id: 'D1', use: 'Justifica el protocolo.' },
            { id: 'D2', use: 'Da contexto general.' },
            { id: 'D9', use: 'Esta fuente no debe salir.' },
          ],
          conflicts: [],
        }),
      }),
    });

    const section = screen.getByRole('region', {
      name: 'En qué documentos se apoya',
    });
    expect(within(section).getByText('docs/ipc.md')).toBeInTheDocument();
    expect(
      within(section).getByText('Ajustes > Remotos'),
    ).toBeInTheDocument();
    expect(within(section).getByText('página 3')).toBeInTheDocument();
    expect(
      within(section).getByText('Justifica el protocolo.'),
    ).toBeInTheDocument();
    expect(within(section).getByText('notas.txt')).toBeInTheDocument();
    expect(
      within(section).getByText('Da contexto general.'),
    ).toBeInTheDocument();
    expect(
      within(section).queryByText('Esta fuente no debe salir.'),
    ).not.toBeInTheDocument();
    expect(
      within(section).getAllByText('Leer el fragmento'),
    ).toHaveLength(2);

    const fragment = section.querySelector('pre.fragment-text');
    expect(fragment).not.toBeNull();
    expect(fragment!.textContent).toBe(textWithHtml);
    expect(fragment!.textContent).toContain('\n');
    expect(section.querySelector('script')).toBeNull();
    expect(section.querySelector('strong')).toBeNull();
  });

  it('muestra contradicciones y fuentes después de las dudas y con su estilo', () => {
    const knowledge: Knowledge = {
      feedback: null,
      files: 1,
      unreadable: [],
      queries: [],
      fragments: [
        {
          id: 'D1',
          path: 'docs/ipc.md',
          section: null,
          page: null,
          text: 'Texto',
        },
      ],
    };
    const first = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge,
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
          sources: [{ id: 'D1', use: 'Sostiene el plan.' }],
          conflicts: ['El documento fija 5 € y el código usa 6 €.'],
          openQuestions: ['Una duda.'],
        }),
      }),
    });

    const conflictHeading = screen.getByRole('heading', {
      name: 'Los documentos no coinciden',
    });
    expect(
      screen.getByText('El documento fija 5 € y el código usa 6 €.').closest(
        '.assumption',
      ),
    ).not.toBeNull();
    const sourcesHeading = screen.getByRole('heading', {
      name: 'En qué documentos se apoya',
    });
    const questionsHeading = screen.getByRole('heading', {
      name: 'He supuesto una cosa',
    });
    expect(isBefore(questionsHeading, conflictHeading)).toBe(true);
    expect(isBefore(questionsHeading, sourcesHeading)).toBe(true);
    first.unmount();

    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge,
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
          sources: [],
          conflicts: ['Otro documento contradice la spec.'],
        }),
      }),
    });
    expect(
      screen.getByText('Otro documento contradice la spec.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'En qué documentos se apoya' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/ninguno afecta a esta petición/),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText('No se ha podido leer ningún documento.'),
    ).not.toBeInTheDocument();
  });

  it('muestra un cuadro de respuesta por duda solo en awaitingSpec, con etiqueta, número y ayuda enlazada', async () => {
    const user = userEvent.setup();
    const questions = [
      '¿Desde qué importe?',
      '¿Qué países con <img src=x onerror="window.__x=1"> y **negrita**?',
    ];
    const onChange = vi.fn();
    const first = render(SpecSummary, {
      run: makeRun({
        phase: { name: 'awaitingSpec' },
        change: makeChange({ openQuestions: questions }),
      }),
      answers: ['', ''],
      onAnswersChange: onChange,
    });

    expect(screen.getAllByRole('textbox')).toHaveLength(2);
    const firstBox = screen.getByRole('textbox', {
      name: 'Tu respuesta a la duda 1',
    });
    const secondBox = screen.getByRole('textbox', {
      name: 'Tu respuesta a la duda 2',
    });
    for (const box of [firstBox, secondBox]) {
      expect(box).toHaveValue('');
      const helpId = box.getAttribute('aria-describedby');
      expect(helpId).toBeTruthy();
      expect(document.getElementById(helpId!)).toHaveTextContent(
        'Vacía: vale lo que he supuesto',
      );
    }
    expect(screen.getAllByText('Tu respuesta')).toHaveLength(2);
    expect(document.querySelector('img')).toBeNull();
    expect(screen.getByText('negrita').tagName).toBe('STRONG');

    await user.type(secondBox, 'UE');
    expect(onChange).toHaveBeenCalledWith(['', 'UE']);
    first.unmount();

    render(SpecSummary, {
      run: makeRun({
        phase: { name: 'drafting' },
        change: makeChange({ openQuestions: questions }),
      }),
    });
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: 'He supuesto 2 cosas' }),
    ).toBeInTheDocument();

    render(SpecSummary, {
      run: makeRun({
        phase: { name: 'awaitingSpec' },
        change: makeChange({ openQuestions: questions }),
      }),
      answers: ['', ''],
      disabled: true,
    });
    for (const box of screen.getAllByRole('textbox')) {
      expect(box).toBeDisabled();
    }
  });

  it('sin fuentes ni contradicciones dice cuántos documentos se consultaron, con singular y cero', () => {
    const baseKnowledge: Knowledge = {
      feedback: null,
      files: 2,
      unreadable: [],
      queries: [],
      fragments: [],
    };
    const first = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: baseKnowledge,
        change: makeChange(),
      }),
    });
    expect(
      screen.getByText(
        'Se han consultado 2 documentos y ninguno afecta a esta petición.',
      ),
    ).toBeInTheDocument();
    first.unmount();

    const second = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: { ...baseKnowledge, files: 1 },
        change: makeChange(),
      }),
    });
    expect(
      screen.getByText(
        'Se ha consultado 1 documento y no afecta a esta petición.',
      ),
    ).toBeInTheDocument();
    second.unmount();

    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: { ...baseKnowledge, files: 0 },
        change: makeChange(),
      }),
    });
    expect(
      screen.getByText('No se ha podido leer ningún documento.'),
    ).toBeInTheDocument();
  });

  it('muestra los documentos no legibles en un desplegable con singular y plural', () => {
    const baseKnowledge: Knowledge = {
      feedback: null,
      files: 0,
      unreadable: [
        { path: 'escaneado.pdf', reason: 'scanned' },
      ],
      queries: [],
      fragments: [],
    };
    const first = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: baseKnowledge,
        change: makeChange(),
      }),
    });
    const single = screen.getByText('1 documento no se ha podido leer');
    expect(single.closest('details')).not.toBeNull();
    expect(
      screen.getByText('escaneado.pdf (sin texto; parece escaneado)'),
    ).toBeInTheDocument();
    first.unmount();

    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: {
          ...baseKnowledge,
          unreadable: [
            { path: 'escaneado.pdf', reason: 'scanned' },
            { path: 'privado', reason: 'denied' },
          ],
        },
        change: makeChange(),
      }),
    });
    expect(
      screen.getByText('2 documentos no se han podido leer'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('privado (no hay permiso para leerlo)'),
    ).toBeInTheDocument();
  });

  it('una ejecución antigua sin knowledge no muestra secciones de documentos', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
        }),
      }),
    });

    expect(
      screen.queryByRole('heading', { name: 'Los documentos no coinciden' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole('heading', { name: 'En qué documentos se apoya' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/ninguno afecta a esta petición/),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/documento no se ha podido leer/),
    ).not.toBeInTheDocument();
    expect(screen.getByText('Motivo.')).toBeInTheDocument();
  });

  it('una ejecución con knowledge y un cambio antiguo sin fuentes ni contradicciones no falla', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        knowledge: {
          feedback: null,
          files: 1,
          unreadable: [],
          queries: [],
          fragments: [],
        },
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
        }),
      }),
    });

    expect(
      screen.getByText(
        'Se ha consultado 1 documento y no afecta a esta petición.',
      ),
    ).toBeInTheDocument();
  });

  it('muestra qué cambia en las especificaciones después de Qué se va a hacer y no aparece si faltan', () => {
    const specChanges: SpecChange[] = [
      {
        capability: 'cesta',
        requirement: 'Envío gratis',
        kind: 'modified',
        before: 'El envío es gratis desde 50 €.',
        after: 'El envío es gratis desde 40 €.',
      },
    ];
    const first = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
        }),
      }),
      specChanges,
    });

    const what = screen.getByRole('heading', { name: 'Qué se va a hacer' });
    const changesHeading = screen.getByRole('heading', {
      name: 'Qué cambia en las especificaciones',
    });
    expect(isBefore(what, changesHeading)).toBe(true);
    expect(screen.getByText('Envío gratis')).toBeInTheDocument();
    first.unmount();

    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
        }),
      }),
    });
    expect(
      screen.queryByRole('heading', {
        name: 'Qué cambia en las especificaciones',
      }),
    ).not.toBeInTheDocument();
  });

  it('muestra los datos sin comprobar antes de las suposiciones con singular, nota y Markdown', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          openQuestions: ['Una duda.'],
          unverified: ['El modelo **gpt-5.2-codex** existe en la CLI.'],
        }),
      }),
    });

    const section = screen.getByRole('region', { name: 'Sin comprobar' });
    const unverifiedHeading = within(section).getByRole('heading', {
      name: '1 dato sin comprobar',
    });
    expect(unverifiedHeading).toBeInTheDocument();
    expect(
      within(section).getByText(
        'El agente no ha podido verificar esto en el repositorio ni en los documentos.',
      ),
    ).toBeInTheDocument();
    const strong = within(section).getByText('gpt-5.2-codex');
    expect(strong.tagName).toBe('STRONG');
    expect(strong.closest('.assumption')).not.toBeNull();

    const assumedHeading = screen.getByRole('heading', {
      name: 'He supuesto una cosa',
    });
    expect(isBefore(unverifiedHeading, assumedHeading)).toBe(true);
  });

  it('muestra en plural los datos sin comprobar y pinta el HTML como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({
          unverified: [`Dato externo ${payload}`, 'Otro dato pendiente'],
        }),
      }),
    });

    const section = screen.getByRole('region', { name: 'Sin comprobar' });
    expect(
      within(section).getByRole('heading', {
        name: '2 datos sin comprobar',
      }),
    ).toBeInTheDocument();
    expect(section.querySelectorAll('.assumption')).toHaveLength(2);
    expect(section.textContent).toContain(`Dato externo ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });

  it('en una ejecución antigua sin unverified o con datos vacíos no muestra el apartado', () => {
    const first = render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({ openQuestions: ['Una duda.'] }),
      }),
    });
    expect(
      screen.queryByRole('region', { name: 'Sin comprobar' }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: 'He supuesto una cosa' }),
    ).toBeInTheDocument();
    first.unmount();

    const oldChange = {
      id: 'cambio-1',
      title: 'Viejo',
      skipSpecs: false,
      openQuestions: [],
      tasks: [],
    } as unknown as Change;
    const second = render(SpecSummary, {
      run: makeRun({ kind: 'change', change: oldChange }),
    });
    expect(
      screen.queryByRole('region', { name: 'Sin comprobar' }),
    ).not.toBeInTheDocument();
    second.unmount();

    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        change: makeChange({ unverified: ['', '   '] }),
      }),
    });
    expect(
      screen.queryByRole('region', { name: 'Sin comprobar' }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(/dato sin comprobar/),
    ).not.toBeInTheDocument();
  });

  it('en un proyecto nuevo muestra preparación y comprobaciones completas con su nota', () => {
    const longCommand =
      'npm run una-orden-muy-larga -- --con-muchas-opciones ' +
      'x'.repeat(180) +
      ' --y-mas-opciones';
    render(SpecSummary, {
      run: makeRun({
        kind: 'project',
        project: makeConfig({
          setup: ['npm ci', 'npm run preparar'],
          checks: [
            {
              name: 'tests',
              command: longCommand,
              fix: 'npm run arreglar-tests -- --todas',
            },
            { name: 'lint', command: 'npm run lint' },
          ],
        }),
        change: makeChange({
          overview: {
            why: 'Para empezar la tienda.',
            what: 'Se crea la base.',
          },
        }),
      }),
      documents: [
        { path: 'proposal.md', content: '## Commands\n\nTexto.' },
      ],
    });

    expect(
      screen.getByRole('heading', { name: 'Comandos que ejecutará la app' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Preparación' })).toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: 'Comprobaciones' }),
    ).toBeInTheDocument();
    expect(screen.getByText('npm ci')).toBeInTheDocument();
    expect(screen.getByText('npm run preparar')).toBeInTheDocument();
    expect(screen.getByText('tests')).toBeInTheDocument();
    expect(screen.getByText('lint')).toBeInTheDocument();
    const command = screen.getByText(longCommand);
    expect(command.tagName === 'CODE' || command.closest('code')).toBeTruthy();
    expect(command.closest('pre')).not.toBeNull();
    expect(
      screen.getByText('npm run arreglar-tests -- --todas'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Al aprobar, se ejecutarán en tu Mac con tus permisos. Quedarán guardados en el proyecto.',
      ),
    ).toBeInTheDocument();
  });

  it('no muestra comandos de proyecto en un cambio normal', () => {
    render(SpecSummary, {
      run: makeRun({
        kind: 'change',
        project: makeConfig({
          setup: ['npm ci'],
          checks: [{ name: 'tests', command: 'npm test' }],
        }),
        change: makeChange({
          overview: { why: 'Motivo.', what: 'Plan.' },
        }),
      }),
    });

    expect(
      screen.queryByRole('heading', { name: 'Comandos que ejecutará la app' }),
    ).not.toBeInTheDocument();
  });
});
