import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import Reviews, {
  latestBlockingFindings,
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
        quote: 'cita menor',
        problem: 'problema menor',
        suggestion: 'sugerencia menor',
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
      'problema menor',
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
      'Problema: problema menor',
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
          quote: 'misma cita',
          problem: 'mismo problema',
          suggestion: '',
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
          quote: 'misma cita',
          problem: 'mismo problema',
          suggestion: '',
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
