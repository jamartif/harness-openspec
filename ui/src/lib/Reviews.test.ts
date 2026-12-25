import { describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import Reviews, {
  latestBlockingFindings,
  latestDismissed,
  latestFindings,
  latestReviews,
} from './Reviews.svelte';
import { findingKey } from './findings';
import type { Review, RunAgent } from './api';

const reviews: Review[] = [
  {
    kind: 'comprehension',
    round: 1,
    summary: 'Ronda vieja de comprensión',
    findings: [
      {
        blocking: false,
        quote: 'cita vieja',
        problem: 'problema viejo',
        suggestion: 'sugerencia vieja',
      },
    ],
  },
  {
    kind: 'design',
    round: 1,
    summary: 'Diseño ronda 1',
    findings: [
      {
        blocking: false,
        quote: 'El total se queda obsoleto al quitar una línea',
        problem: 'No se recalcula el importe final',
        suggestion: 'Recalcula el importe',
      },
    ],
  },
  {
    kind: 'comprehension',
    round: 2,
    summary: 'Comprensión ronda 2',
    findings: [
      {
        blocking: false,
        quote: 'cita menor 2',
        problem: 'problema menor 2',
        suggestion: 'sugerencia menor 2',
      },
      {
        blocking: true,
        quote: 'cita bloqueante',
        problem: 'problema bloqueante',
        suggestion: 'sugerencia bloqueante',
      },
    ],
  },
];

describe('Reviews', () => {
  it('elige la última ronda de cada tipo y pone los bloqueantes primero', () => {
    expect(latestReviews(reviews).map((review) => review.summary)).toEqual([
      'Comprensión ronda 2',
      'Diseño ronda 1',
    ]);
    expect(latestFindings(reviews).map((finding) => finding.problem)).toEqual([
      'problema bloqueante',
      'problema menor 2',
      'No se recalcula el importe final',
    ]);
    expect(
      latestBlockingFindings(reviews).map((finding) => finding.problem),
    ).toEqual(['problema bloqueante']);
  });

  it('muestra resúmenes y hallazgos de la última ronda', () => {
    render(Reviews, { reviews, title: 'Revisión de la propuesta' });

    expect(screen.getByText('Revisión de la propuesta')).toBeInTheDocument();
    expect(screen.getByText('Comprensión ronda 2')).toBeInTheDocument();
    expect(screen.getByText('Diseño ronda 1')).toBeInTheDocument();
    expect(
      screen.queryByText('Ronda vieja de comprensión'),
    ).not.toBeInTheDocument();
    expect(screen.queryByText('cita vieja')).not.toBeInTheDocument();

    const findingItems = document.querySelectorAll('.finding');
    expect(
      [...findingItems].map(
        (item) => item.querySelectorAll('p')[2].textContent,
      ),
    ).toEqual([
      'Problema: problema bloqueante',
      'Problema: problema menor 2',
      'Problema: No se recalcula el importe final',
    ]);
    expect(screen.getByText('Bloqueante')).toBeInTheDocument();
    expect(screen.getAllByText('Menor')).toHaveLength(2);
  });

  it('distingue el código de los textos de la revisión', () => {
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'diff',
          round: 1,
          summary: 'Falla `stage` con `nested/`.',
          findings: [],
        },
      ],
    });
    const summary = document.querySelector('.review-summary');
    expect(summary).toHaveTextContent('Falla stage con nested/.');
    expect(
      [...summary!.querySelectorAll('code')].map((code) => code.textContent),
    ).toEqual(['stage', 'nested/']);
  });

  it('avisa cuando no hay revisiones', () => {
    render(Reviews, { reviews: [], title: 'Revisión' });
    expect(screen.getByText('Sin revisiones.')).toBeInTheDocument();
  });

  it('pinta el HTML de los hallazgos como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'diff',
          round: 1,
          summary: `resumen ${payload}`,
          findings: [
            {
              blocking: true,
              quote: `cita ${payload}`,
              problem: `problema ${payload}`,
              suggestion: `sugerencia ${payload}`,
            },
          ],
        },
      ],
    });
    expect(screen.getByText(`resumen ${payload}`)).toBeInTheDocument();
    expect(screen.getByText(`cita ${payload}`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });
});

describe('Reviews: versión anterior', () => {
  it('muestra el aviso bajo el título cuando outdated y hay revisiones', () => {
    render(Reviews, {
      title: 'Revisión de la propuesta',
      reviews,
      outdated: true,
    });

    const title = screen.getByRole('heading', {
      level: 2,
      name: 'Revisión de la propuesta',
    });
    const note = screen.getByText(
      'Estas revisiones son de una versión anterior de la propuesta.',
    );
    expect(title.compareDocumentPosition(note)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(title.nextElementSibling).toBe(note);
  });

  it('no muestra el aviso si no hay revisiones que enseñar', () => {
    render(Reviews, {
      title: 'Revisión de la propuesta',
      reviews: [],
      outdated: true,
    });
    expect(
      screen.queryByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).not.toBeInTheDocument();
  });

  it('no muestra el aviso sin outdated', () => {
    render(Reviews, {
      title: 'Revisión de la propuesta',
      reviews,
    });
    expect(
      screen.queryByText(
        'Estas revisiones son de una versión anterior de la propuesta.',
      ),
    ).not.toBeInTheDocument();
  });
});

describe('Reviews: revisión completa', () => {
  it('rotula y ordena los cuatro revisores', () => {
    render(Reviews, {
      title: 'Revisión de la propuesta',
      reviews: (
        ['readiness', 'design', 'simplicity', 'comprehension'] as const
      ).map((kind) => ({ kind, round: 1, summary: kind, findings: [] })),
    });
    expect(
      [...document.querySelectorAll('.review-heading strong')].map(
        (element) => element.textContent,
      ),
    ).toEqual(['Comprensión', 'Simplicidad', 'Diseño', 'Preparación']);
  });
});

function runAgent(id: string, name: string): RunAgent {
  return {
    id,
    name,
    kind: 'reviewer',
    paths: [],
    stages: ['diff'],
    choice: null,
    skills: [],
    hash: `h-${id}`,
  };
}

describe('Reviews: agentes propios', () => {
  const agents = [runAgent('g1', 'Seguridad'), runAgent('g2', 'Rendimiento')];
  const customReviews: Review[] = [
    {
      kind: 'diff',
      round: 1,
      summary: 'Diff ronda 1',
      findings: [],
    },
    {
      kind: 'custom',
      agent: 'g2',
      round: 1,
      summary: 'Rendimiento ronda 1',
      findings: [],
    },
    {
      kind: 'custom',
      agent: 'g1',
      round: 1,
      summary: 'Seguridad ronda 1',
      findings: [],
    },
    {
      kind: 'custom',
      agent: 'g2',
      round: 2,
      summary: 'Rendimiento ronda 2',
      findings: [
        {
          blocking: false,
          quote: 'Recalcula la lista en cada render',
          problem: 'El render cuesta demasiado',
          suggestion: 'Memoriza el cálculo',
        },
      ],
    },
    {
      kind: 'custom',
      agent: 'g1',
      round: 2,
      summary: 'Seguridad ronda 2',
      findings: [
        {
          blocking: false,
          quote: 'Inserta HTML sin escapar',
          problem: 'Permite inyectar marcado',
          suggestion: 'Escapa el texto',
        },
      ],
    },
  ];

  it('guarda la última ronda de cada agente y los coloca tras los de serie en el orden de run.agents', () => {
    expect(
      latestReviews(customReviews, agents).map((review) => review.summary),
    ).toEqual([
      'Diff ronda 1',
      'Seguridad ronda 2',
      'Rendimiento ronda 2',
    ]);
    expect(
      latestReviews(customReviews).map((review) => review.summary),
    ).toEqual([
      'Diff ronda 1',
      'Rendimiento ronda 2',
      'Seguridad ronda 2',
    ]);
  });

  it('muestra el nombre de cada agente, su ronda y sus hallazgos sin confundirlos', () => {
    render(Reviews, {
      title: 'Revisión del resultado',
      reviews: customReviews,
      agents,
    });
    expect(
      [...document.querySelectorAll('.review-heading strong')].map(
        (element) => element.textContent,
      ),
    ).toEqual(['Diff', 'Seguridad', 'Rendimiento']);
    expect(screen.getByText('Seguridad ronda 2')).toBeInTheDocument();
    expect(screen.getByText('Rendimiento ronda 2')).toBeInTheDocument();
    expect(screen.queryByText('Seguridad ronda 1')).not.toBeInTheDocument();
    expect(screen.queryByText('Rendimiento ronda 1')).not.toBeInTheDocument();
    expect(document.querySelectorAll('.finding')).toHaveLength(2);

    const findings = latestFindings(customReviews, agents);
    expect(findings).toHaveLength(2);
    expect(new Set(findings.map((finding) => findingKey(finding))).size).toBe(2);
  });

  it('llama Agente retirado a un agente que ya no está en la ejecución', () => {
    render(Reviews, {
      title: 'Revisión del resultado',
      reviews: [
        {
          kind: 'custom',
          agent: 'g9',
          round: 1,
          summary: 'Hallazgo de un agente quitado',
          findings: [],
        },
      ],
      agents,
    });
    expect(screen.getByText('Agente retirado')).toBeInTheDocument();
  });

  it('no enseña lo que dijo en una ronda anterior un agente que ya no revisa', () => {
    const finding = {
      blocking: true,
      quote: 'total = 0',
      problem: 'Ya corregido',
      suggestion: '',
    };
    const reviews: Review[] = [
      { kind: 'diff', round: 1, summary: 'uno', findings: [] },
      { kind: 'custom', agent: 'g9', round: 1, summary: 'vieja', findings: [finding] },
      { kind: 'diff', round: 2, summary: 'dos', findings: [] },
    ];
    expect(latestReviews(reviews).map((review) => review.summary)).toEqual(['dos']);
    expect(latestFindings(reviews)).toEqual([]);
  });
});

describe('Reviews: hallazgos repetidos agrupados', () => {
  const quote = 'El envío es gratis a partir de 50 €';
  const problem = 'El requisito fija 50 € pero el código usa 40 €';

  it('muestra una vez el hallazgo en que coinciden los cuatro revisores con sus variantes', () => {
    const fullReviews: Review[] = [
      {
        kind: 'comprehension',
        round: 1,
        summary: 'Comprensión',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: 'Sugerencia de comprensión',
          },
        ],
      },
      {
        kind: 'simplicity',
        round: 1,
        summary: 'Simplicidad',
        findings: [{ blocking: true, quote, problem, suggestion: '' }],
      },
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: 'Sugerencia de diseño',
          },
        ],
      },
      {
        kind: 'readiness',
        round: 1,
        summary: 'Preparación',
        findings: [{ blocking: false, quote, problem, suggestion: '' }],
      },
    ];

    const findings = latestFindings(fullReviews);
    expect(findings).toHaveLength(1);
    expect(findings[0].blocking).toBe(true);
    expect(findings[0].reviewers).toEqual([
      'Comprensión',
      'Simplicidad',
      'Diseño',
      'Preparación',
    ]);
    expect(findings[0].variants?.map((variant) => variant.reviewer)).toEqual([
      'Comprensión',
      'Diseño',
      'Preparación',
    ]);
    expect(findings[0].suggestion).toBe('Sugerencia de comprensión');

    render(Reviews, {
      title: 'Revisión de la propuesta',
      reviews: fullReviews,
    });

    expect(document.querySelectorAll('.finding')).toHaveLength(1);
    expect(
      screen.getByText(
        'Bloqueante · Comprensión, Simplicidad, Diseño y Preparación',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('Otras redacciones (3)')).toBeInTheDocument();
    const details = document.querySelector<HTMLElement>(
      'details.finding-variants',
    )!;
    expect(details).not.toHaveAttribute('open');
    expect(within(details).getByText('Comprensión')).toBeInTheDocument();
    expect(within(details).getByText('Diseño')).toBeInTheDocument();
    expect(within(details).getByText('Preparación')).toBeInTheDocument();
    expect(within(details).getAllByText(problem)).toHaveLength(3);
    expect(
      within(details).getByText('Sugerencia de comprensión'),
    ).toBeInTheDocument();
    expect(
      within(details).getByText('Sugerencia de diseño'),
    ).toBeInTheDocument();
  });

  it('con dos revisores usa el singular de variante, no muestra sugerencia vacía y pinta HTML como texto', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const twoReviews: Review[] = [
      {
        kind: 'comprehension',
        round: 1,
        summary: 'Comprensión',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: 'Usa la constante compartida',
          },
        ],
      },
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: false,
            quote,
            problem,
            suggestion: payload,
          },
        ],
      },
    ];

    expect(latestFindings(twoReviews)).toHaveLength(1);
    render(Reviews, { title: 'Revisión', reviews: twoReviews });

    expect(
      screen.getByText('Menor · Comprensión y Diseño'),
    ).toBeInTheDocument();
    expect(screen.getByText('Otra redacción (1)')).toBeInTheDocument();
    const details = document.querySelector<HTMLElement>(
      'details.finding-variants',
    )!;
    expect(within(details).getByText('Diseño')).toBeInTheDocument();
    expect(within(details).getByText(payload)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();

    const withoutSuggestion: Review[] = [
      twoReviews[0],
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [{ blocking: false, quote, problem, suggestion: '' }],
      },
    ];
    render(Reviews, {
      title: 'Revisión sin sugerencia',
      reviews: withoutSuggestion,
    });
    const secondDetails = document.querySelectorAll(
      'details.finding-variants',
    )[1];
    expect(
      within(secondDetails as HTMLElement).queryByText('Sugerencia:'),
    ).not.toBeInTheDocument();
  });

  it('hereda el since más bajo del grupo al mostrar el hallazgo pendiente', () => {
    const grouped: Review[] = [
      {
        kind: 'comprehension',
        round: 3,
        summary: 'Comprensión',
        findings: [
          { blocking: false, quote, problem, suggestion: '', since: 3 },
        ],
      },
      {
        kind: 'design',
        round: 3,
        summary: 'Diseño',
        findings: [
          { blocking: false, quote, problem, suggestion: '', since: 1 },
        ],
      },
    ];
    expect(latestFindings(grouped)[0].since).toBe(1);

    render(Reviews, { title: 'Revisión', reviews: grouped });
    expect(
      screen.getByText(
        'Menor · Comprensión y Diseño · Pendiente desde la ronda 1',
      ),
    ).toBeInTheDocument();
  });

  it('agrupa también los agentes propios con su nombre y conserva claves estables', () => {
    const agents = [runAgent('g1', 'Seguridad'), runAgent('g2', 'Rendimiento')];
    const custom: Review[] = [
      {
        kind: 'custom',
        agent: 'g2',
        round: 1,
        summary: 'Rendimiento',
        findings: [
          { blocking: true, quote, problem, suggestion: '' },
        ],
      },
      {
        kind: 'custom',
        agent: 'g1',
        round: 1,
        summary: 'Seguridad',
        findings: [
          { blocking: false, quote, problem, suggestion: 'Comprueba el límite' },
        ],
      },
    ];

    const findings = latestFindings(custom, agents);
    expect(findings).toHaveLength(1);
    expect(findings[0].blocking).toBe(true);
    expect(findings[0].reviewers).toEqual(['Seguridad', 'Rendimiento']);
    expect(findings[0].suggestion).toBe('Comprueba el límite');
    expect(findings[0].variants?.map((variant) => variant.reviewer)).toEqual([
      'Seguridad',
    ]);
    expect(new Set(findings.map(findingKey)).size).toBe(1);

    const repeated = latestFindings(custom, agents);
    expect(repeated.map(findingKey)).toEqual(findings.map(findingKey));

    render(Reviews, {
      title: 'Revisión del resultado',
      reviews: custom,
      agents,
    });
    expect(
      screen.getByText('Bloqueante · Seguridad y Rendimiento'),
    ).toBeInTheDocument();
  });
});

describe('Reviews: hallazgos entre rondas', () => {
  it('indica desde qué ronda está pendiente un hallazgo y no lo hace si falta since', () => {
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'design',
          round: 3,
          summary: 'Diseño ronda 3',
          findings: [
            {
              blocking: true,
              quote: 'cita A',
              problem: 'problema A',
              suggestion: '',
              since: 1,
            },
            {
              blocking: false,
              quote: 'cita B',
              problem: 'problema B',
              suggestion: '',
            },
          ],
        },
      ],
    });

    expect(
      screen.getByText('Bloqueante · Pendiente desde la ronda 1'),
    ).toBeInTheDocument();
    expect(screen.getByText('Menor')).toBeInTheDocument();
    expect(screen.getAllByText(/Pendiente desde la ronda/)).toHaveLength(1);
  });

  it('muestra los resueltos de la última ronda en un desplegable cerrado', () => {
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Diseño ronda 1',
          findings: [],
          resolved: [
            {
              problem: 'problema viejo resuelto',
              blocking: false,
              since: 1,
              note: 'motivo viejo',
            },
          ],
        },
        {
          kind: 'design',
          round: 3,
          summary: 'Diseño ronda 3',
          commit: 'abc123',
          findings: [],
          resolved: [
            {
              problem: 'falta validar el límite',
              blocking: true,
              since: 1,
              note: 'Ahora se comprueba antes de guardar',
            },
            {
              problem: 'el mensaje no aclara el error',
              blocking: false,
              since: 2,
              note: 'El texto explica qué hacer',
            },
          ],
        },
      ],
    });

    expect(screen.getByText('Resueltos en esta ronda (2)')).toBeInTheDocument();
    expect(
      screen.queryByText('problema viejo resuelto'),
    ).not.toBeInTheDocument();
    const details = document.querySelector<HTMLElement>(
      'details.resolved-findings',
    )!;
    expect(details).not.toHaveAttribute('open');
    expect(within(details).getByText('falta validar el límite')).toBeInTheDocument();
    expect(
      within(details).getByText('Ahora se comprueba antes de guardar'),
    ).toBeInTheDocument();
    expect(
      within(details).getByText('el mensaje no aclara el error'),
    ).toBeInTheDocument();
    expect(within(details).getByText('El texto explica qué hacer')).toBeInTheDocument();
  });

  it('no muestra el desplegable si no hay resueltos y lee datos antiguos sin los campos nuevos', () => {
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Diseño antiguo',
          findings: [
            {
              blocking: false,
              quote: 'cita antigua',
              problem: 'problema antiguo',
              suggestion: '',
            },
          ],
        },
      ],
    });

    expect(screen.queryByText(/Resueltos en esta ronda/)).not.toBeInTheDocument();
    expect(document.querySelector('details.resolved-findings')).toBeNull();
    expect(screen.queryByText(/Pendiente desde la ronda/)).not.toBeInTheDocument();
    expect(screen.getByText('Menor')).toBeInTheDocument();
  });
});

describe('Reviews: hallazgos descartados', () => {
  const quote = 'El envío es gratis a partir de 50 €';
  const problemA = 'El requisito fija 50 € pero el código usa 40 €';
  const problemB = 'El requisito fija 50 € pero el código usa 30 €';

  function deferred<T>() {
    let resolve!: (value: T) => void;
    const promise = new Promise<T>((res) => {
      resolve = res;
    });
    return { promise, resolve };
  }

  it('deja fuera los descartados antes de agrupar y reúne aparte los descartados de la última ronda', () => {
    const mixed: Review[] = [
      {
        kind: 'comprehension',
        round: 1,
        summary: 'Comprensión',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemA,
            suggestion: '',
            dismissed: true,
          },
        ],
      },
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemA,
            suggestion: '',
          },
        ],
      },
    ];

    const active = latestFindings(mixed);
    expect(active).toHaveLength(1);
    expect(active[0].reviewers).toBeUndefined();
    expect(active[0].variants).toBeUndefined();

    const dismissed = latestDismissed(mixed);
    expect(dismissed).toHaveLength(1);
    expect(dismissed[0].problem).toBe(problemA);
    expect(dismissed[0].reviewers).toEqual(['Comprensión']);
    expect(latestBlockingFindings(mixed)).toEqual([]);
  });

  it('descarta un grupo con las dos parejas originales y desactiva los botones mientras envía', async () => {
    const user = userEvent.setup();
    const pending = deferred<void>();
    const onDismiss = vi.fn().mockReturnValue(pending.promise);
    const grouped: Review[] = [
      {
        kind: 'comprehension',
        round: 1,
        summary: 'Comprensión',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemA,
            suggestion: '',
          },
        ],
      },
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: false,
            quote,
            problem: problemB,
            suggestion: '',
          },
        ],
      },
    ];
    render(Reviews, { title: 'Revisión', reviews: grouped, onDismiss });

    const button = screen.getByRole('button', {
      name: `No es un problema: ${problemA}`,
    });
    await user.click(button);

    expect(onDismiss).toHaveBeenCalledWith(
      [
        { quote, problem: problemA },
        { quote, problem: problemB },
      ],
      true,
    );
    expect(button).toBeDisabled();

    pending.resolve();
    await waitFor(() => expect(button).not.toBeDisabled());
  });

  it('muestra los descartados en un desplegable cerrado con quién lo señaló y permite deshacer', async () => {
    const user = userEvent.setup();
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    const reviews: Review[] = [
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: true,
            quote: 'cita',
            problem: 'problema descartado',
            suggestion: '',
            dismissed: true,
          },
        ],
      },
    ];
    const rendered = render(Reviews, {
      title: 'Revisión',
      reviews,
      onDismiss,
    });

    expect(screen.getByText('Sin hallazgos pendientes.')).toBeInTheDocument();
    expect(screen.queryByText('Sin hallazgos.')).not.toBeInTheDocument();
    const details = document.querySelector<HTMLElement>(
      'details.dismissed-findings',
    )!;
    expect(details).not.toHaveAttribute('open');
    expect(within(details).getByText('Descartados (1)')).toBeInTheDocument();
    expect(within(details).getByText('Diseño')).toBeInTheDocument();
    expect(within(details).getByText('problema descartado')).toBeInTheDocument();

    const undo = within(details).getByRole('button', {
      name: 'Deshacer: problema descartado',
      hidden: true,
    });
    await user.click(undo);
    expect(onDismiss).toHaveBeenCalledWith(
      [{ quote: 'cita', problem: 'problema descartado' }],
      false,
    );

    const active: Review[] = [
      {
        kind: 'design',
        round: 1,
        summary: 'Diseño',
        findings: [
          {
            blocking: true,
            quote: 'cita',
            problem: 'problema descartado',
            suggestion: '',
          },
        ],
      },
    ];
    await rendered.rerender({ title: 'Revisión', reviews: active, onDismiss });
    expect(screen.queryByText('Descartados (1)')).not.toBeInTheDocument();
    expect(
      screen.getByText('problema descartado'),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', {
        name: 'No es un problema: problema descartado',
      }),
    ).toBeInTheDocument();
  });

  it('sin onDismiss no ofrece botones y muestra igualmente los descartados', () => {
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Diseño',
          findings: [
            {
              blocking: false,
              quote: 'cita activa',
              problem: 'problema activo',
              suggestion: '',
            },
            {
              blocking: false,
              quote: 'cita vieja',
              problem: 'problema descartado',
              suggestion: '',
              dismissed: true,
            },
          ],
        },
      ],
    });

    expect(screen.queryByRole('button')).not.toBeInTheDocument();
    expect(screen.getByText('Descartados (1)')).toBeInTheDocument();
  });

  it('lee ejecuciones antiguas sin el campo dismissed y sigue ofreciendo descartar', () => {
    const onDismiss = vi.fn().mockResolvedValue(undefined);
    render(Reviews, {
      title: 'Revisión',
      reviews: [
        {
          kind: 'design',
          round: 1,
          summary: 'Diseño antiguo',
          findings: [
            {
              blocking: false,
              quote: 'cita antigua',
              problem: 'problema antiguo',
              suggestion: '',
            },
          ],
        },
      ],
      onDismiss,
    });

    expect(screen.queryByText(/Descartados/)).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', {
        name: 'No es un problema: problema antiguo',
      }),
    ).toBeInTheDocument();
  });
});
