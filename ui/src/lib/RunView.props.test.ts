import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import { makeRun, makeRunDetails } from '../test/fixtures';

const { getRunMock, runEventsMock } = vi.hoisted(() => ({
  getRunMock: vi.fn(),
  runEventsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    getRun: getRunMock,
    runEvents: runEventsMock,
  };
});

import RunView from './RunView.svelte';

describe('RunView propiedades nuevas', () => {
  it('acepta projectName y onRunChanged aunque todavía no los use', async () => {
    getRunMock.mockResolvedValue(
      makeRunDetails({
        run: makeRun({
          id: 'r1',
          request: 'Petición visible',
          phase: { name: 'preparing' },
        }),
        working: false,
      }),
    );
    runEventsMock.mockResolvedValue({ events: [], total: 0 });
    const onRunChanged = vi.fn();

    const { container } = render(RunView, {
      runId: 'r1',
      projectName: 'Tienda',
      onRunChanged,
      onBack: vi.fn(),
      onOpenProjectSettings: vi.fn(),
    });

    expect(await screen.findByText('Petición visible')).toBeInTheDocument();
    expect(container.querySelector('section.run-view')).not.toBeNull();
  });
});
