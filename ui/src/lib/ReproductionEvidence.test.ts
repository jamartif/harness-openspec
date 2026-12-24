import { describe, expect, it } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import ReproductionEvidence from './ReproductionEvidence.svelte';
import type { CheckResult, Reproduction } from './api';

function reproduction(overrides: Partial<Reproduction> = {}): Reproduction {
  return {
    checks: [
      {
        name: 'tests',
        passed: false,
        failedBefore: false,
        outputTail: 'línea 1\nlínea 2\nlínea 3\nlínea 4\nlínea 5\nlínea 6\nlínea 7\nlínea 8',
        durationMs: 100,
      },
    ],
    commit: 'abc',
    testFiles: ['tests/envio.test.ts'],
    files: [],
    ...overrides,
  };
}

describe('ReproductionEvidence', () => {
  it('muestra las últimas 6 líneas, la salida completa desplegable y el estado final', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    const resultChecks: CheckResult[] = [
      {
        name: `tests ${payload}`,
        passed: true,
        failedBefore: false,
        outputTail: '',
        durationMs: 10,
      },
    ];
    const { container } = render(ReproductionEvidence, {
      reproduction: reproduction({
        checks: [
          {
            name: `tests ${payload}`,
            passed: false,
            failedBefore: false,
            outputTail: `línea 1\nlínea 2\nlínea 3\nlínea 4\nlínea 5\nlínea 6\nlínea 7\nlínea 8 ${payload}`,
            durationMs: 100,
          },
        ],
      }),
      resultChecks,
    });

    expect(
      screen.getByRole('heading', { name: 'La prueba de que está arreglado' }),
    ).toBeInTheDocument();
    expect(screen.getByText('Antes fallaba')).toBeInTheDocument();
    expect(screen.getByText('Ahora pasa')).toBeInTheDocument();
    expect(screen.getByText('Correcta')).toBeInTheDocument();

    const shortOutput = container.querySelector('pre.output-lines')!.textContent ?? '';
    expect(shortOutput.startsWith('línea 3')).toBe(true);
    expect(shortOutput).not.toContain('línea 2');
    expect(shortOutput).toContain('línea 8');

    const details = container.querySelector('details.full-output')!;
    expect(within(details as HTMLElement).getByText('Ver salida completa')).toBeInTheDocument();
    expect((details as HTMLElement).textContent).toContain('línea 1');
    expect(document.body.textContent).toContain(`tests ${payload}`);
    expect(document.querySelector('img')).toBeNull();
  });

  it('conserva el aviso de test cambiado y oculta las columnas', () => {
    render(ReproductionEvidence, {
      reproduction: reproduction(),
      reproductionChanged: true,
    });
    expect(
      screen.getByText(
        'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText('Antes fallaba')).not.toBeInTheDocument();
  });

  it('avisa cuando el test está dentro de un archivo de código', () => {
    render(ReproductionEvidence, {
      reproduction: reproduction({ testFiles: [] }),
    });
    expect(
      screen.getByText(
        'El test está dentro de un archivo de código: comprueba en el diff que el arreglo no lo cambia.',
      ),
    ).toBeInTheDocument();
  });

  it('muestra sin resultado o sin comprobaciones cuando faltan datos', () => {
    const first = render(ReproductionEvidence, {
      reproduction: reproduction(),
      resultChecks: [],
    });
    expect(screen.getByText('Ahora')).toBeInTheDocument();
    expect(screen.getByText('Sin resultado')).toBeInTheDocument();
    first.unmount();

    render(ReproductionEvidence, {
      reproduction: reproduction({ checks: [] }),
      resultChecks: [],
    });
    expect(screen.getByText('Sin comprobaciones de reproducción.')).toBeInTheDocument();
  });
});
