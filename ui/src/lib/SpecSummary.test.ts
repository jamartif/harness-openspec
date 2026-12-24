import { describe, expect, it } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import SpecSummary from './SpecSummary.svelte';
import { makeRun } from '../test/fixtures';
import type { Change } from './api';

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
});
