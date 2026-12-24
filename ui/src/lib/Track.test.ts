import { describe, expect, it } from 'vitest';
import { render, within } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import Track from './Track.svelte';
import type { Phase } from './api';
import { TRACK_STEPS } from './phases';

function renderTrack(
  phase: Phase,
  working = false,
  resumePhase: Phase | null = null,
) {
  return render(Track, { phase, working, resumePhase });
}

describe('Track', () => {
  it('pinta los siete pasos con las dos decisiones como rombos', () => {
    const { getByRole } = renderTrack({ name: 'preparing' }, true);
    const list = getByRole('list', { name: 'Progreso' });
    const items = within(list).getAllByRole('listitem');
    expect(items.map((item) => item.textContent?.trim())).toEqual(
      [...TRACK_STEPS],
    );
    expect(items[2]).toHaveClass('decision');
    expect(items[5]).toHaveClass('decision');
    expect(items[0]).not.toHaveClass('decision');
    expect(items[1]).not.toHaveClass('decision');
  });

  it('cuenta reviewingSpec como Proponer', () => {
    const { getByRole } = renderTrack({ name: 'reviewingSpec' }, true);
    const items = within(
      getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    const current = items.filter(
      (item) => item.getAttribute('aria-current') === 'step',
    );
    expect(current).toHaveLength(1);
    expect(current[0]).toHaveTextContent('Proponer');
    expect(current[0]).toHaveClass('working');
    expect(items[0]).toHaveClass('done');
    expect(within(items[0]).getByText('hecho')).toBeInTheDocument();
  });

  it('marca el paso actual que espera al usuario y los anteriores como hechos', () => {
    const { getByRole } = renderTrack({ name: 'awaitingSpec' });
    const items = within(
      getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    expect(items[2]).toHaveAttribute('aria-current', 'step');
    expect(items[2]).toHaveTextContent('Tu decisión');
    expect(items[2]).toHaveClass('decision');
    expect(items[2]).toHaveClass('waiting');
    expect(items[0]).toHaveClass('done');
    expect(items[1]).toHaveClass('done');
    expect(items[3]).not.toHaveClass('done');
    expect(items.filter((item) => item.hasAttribute('aria-current'))).toHaveLength(
      1,
    );
  });

  it('en awaitingResult la segunda decisión es la actual', () => {
    const { getByRole } = renderTrack({ name: 'awaitingResult' });
    const items = within(
      getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    expect(items[5]).toHaveAttribute('aria-current', 'step');
    expect(items[5]).toHaveClass('decision');
    expect(items[5]).toHaveClass('waiting');
    for (let index = 0; index < 5; index += 1) {
      expect(items[index]).toHaveClass('done');
    }
    expect(items[6]).not.toHaveClass('done');
  });

  it('necesita ayuda se sitúa en el paso de resumePhase y usa el color de espera', () => {
    const { getByRole } = renderTrack(
      { name: 'needsHelp' },
      false,
      { name: 'implementing', task: 1, attempt: 1 },
    );
    const items = within(
      getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    expect(items[3]).toHaveAttribute('aria-current', 'step');
    expect(items[3]).toHaveTextContent('Implementar');
    expect(items[3]).toHaveClass('waiting');
    expect(items[3]).not.toHaveClass('working');
    expect(items[2]).toHaveClass('done');
    expect(items[4]).not.toHaveClass('done');
  });

  it('en pausa usa el color tenue del paso actual', () => {
    const { getByRole } = renderTrack(
      { name: 'implementing', task: 1, attempt: 1 },
      false,
    );
    const items = within(
      getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    expect(items[3]).toHaveAttribute('aria-current', 'step');
    expect(items[3]).toHaveClass('paused');
    expect(items[3]).not.toHaveClass('working');
    expect(items[3]).not.toHaveClass('waiting');
  });

  it('entregada marca todos los pasos hechos y descartada no muestra la vía', () => {
    const delivered = renderTrack({ name: 'delivered' });
    const items = within(
      delivered.getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');
    expect(items).toHaveLength(7);
    for (const item of items) {
      expect(item).toHaveClass('done');
      expect(item).not.toHaveAttribute('aria-current');
      expect(within(item).getByText('hecho')).toBeInTheDocument();
    }
    delivered.unmount();

    const discarded = renderTrack({ name: 'discarded' });
    expect(
      within(discarded.container).queryByRole('list', { name: 'Progreso' }),
    ).not.toBeInTheDocument();
    expect(discarded.container.textContent?.trim()).toBe('');
  });

  it('oculta los nombres que no son del paso actual en contenedores estrechos y para el pulso con movimiento reducido', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/Track.svelte'),
      'utf8',
    );
    expect(source).toContain('container-type: inline-size');
    expect(source).toContain('@container (max-width: 559.98px)');
    expect(source).toContain('prefers-reduced-motion: reduce');
    expect(source).toContain('animation: track-pulse');
  });
});

describe('Track: revisión completa', () => {
  const items = (phase: Phase, depth?: 'quick' | 'full', resume?: Phase) =>
    within(
      render(Track, {
        phase,
        depth,
        working: false,
        resumePhase: resume ?? null,
      }).getByRole('list', { name: 'Progreso' }),
    ).getAllByRole('listitem');

  it('añade Alcance y su decisión, con nueve pasos', () => {
    const list = items({ name: 'awaitingScope' }, 'full');
    expect(list.map((item) => item.querySelector('.step-label')?.textContent)).toEqual([
      'Preparar',
      'Alcance',
      'Tu decisión',
      'Proponer',
      'Tu decisión',
      'Implementar',
      'Revisar',
      'Tu decisión',
      'Entregar',
    ]);
    expect(list[2]).toHaveClass('decision', 'waiting');
    expect(list[4]).toHaveClass('decision');
    expect(list[7]).toHaveClass('decision');
  });

  it('desplaza las fases siguientes', () => {
    const list = items({ name: 'needsHelp' }, 'full', { name: 'drafting' });
    expect(list[3]).toHaveAttribute('aria-current', 'step');
  });

  it('una ejecución rápida conserva sus siete pasos', () => {
    const list = items({ name: 'awaitingSpec' }, 'quick');
    expect(list).toHaveLength(7);
    expect(list[2]).toHaveAttribute('aria-current', 'step');
  });
});
