import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import HelpDecision from './HelpDecision.svelte';
import { resetModels } from './models.svelte';
import { defaultModelLists, defaultModels, makeRun } from '../test/fixtures';
import type { CliModels, Models, Run } from './api';

const { listModelsMock } = vi.hoisted(() => ({ listModelsMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, listModels: listModelsMock };
});

function lists(): CliModels[] {
  return defaultModelLists().map((entry) => ({
    ...entry,
    models: entry.models.map((model) => ({
      ...model,
      efforts:
        entry.cli === 'claude'
          ? ['low', 'medium', 'high']
          : entry.cli === 'codex'
            ? ['low', 'high']
            : null,
      defaultEffort: entry.cli === 'claude' ? 'medium' : null,
    })),
  }));
}

function helpRun(overrides: Parameters<typeof makeRun>[0] = {}): Run {
  return makeRun({
    id: 'r1',
    phase: { name: 'needsHelp' },
    models: defaultModels(),
    help: {
      reason: 'El modelo no está disponible.',
      detail: 'Detalle.',
      resumePhase: { name: 'implementing', task: 0, attempt: 1 },
    },
    ...overrides,
  });
}

async function waitLoaded() {
  await waitFor(() =>
    expect(screen.queryByText('Buscando modelos…')).not.toBeInTheDocument(),
  );
}

beforeEach(() => {
  localStorage.clear();
  listModelsMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(lists());
});

describe('HelpDecision: esfuerzo', () => {
  it('cambiar solo el esfuerzo cuenta como cambio y se envía al reintentar', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: helpRun(), onRetry });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await waitLoaded();
    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('');

    await user.selectOptions(effort, 'high');
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Cerrar' }));
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));

    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(onRetry.mock.calls[0][0]).toEqual({
      drafter: {
        cli: 'claude',
        model: 'claude-opus-5-6',
        effort: 'high',
      },
      reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
      implementer: {
        cli: 'opencode',
        model: 'opencode-go/deepseek-v4.1-flash',
      },
      escalation: null,
    });

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await waitLoaded();
    expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue('high');
  });

  it('con el esfuerzo igual que el guardado no hay cambios; al cambiarlo sí, y al volver al del modelo se quita', async () => {
    const user = userEvent.setup();
    const models: Models = {
      ...defaultModels(),
      drafter: {
        cli: 'claude',
        model: 'claude-opus-5-6',
        effort: 'high',
      },
    };
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: helpRun({ models }), onRetry });

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenLastCalledWith(null, null);

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await waitLoaded();
    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('high');
    await user.selectOptions(effort, 'low');
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry.mock.calls.at(-1)?.[0].drafter).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'low',
    });

    await user.selectOptions(
      screen.getByLabelText('Esfuerzo para redactar'),
      '',
    );
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    const sent = onRetry.mock.calls.at(-1)?.[0];
    expect(sent.drafter).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
    });
    expect(sent.drafter).not.toHaveProperty('effort');
  });

  it('el refuerzo con el mismo modelo y otro esfuerzo cuenta como cambio y se envía', async () => {
    const user = userEvent.setup();
    const base = defaultModels();
    const models: Models = {
      ...base,
      implementer: { cli: 'claude', model: 'claude-opus-5-6' },
      escalation: {
        cli: 'claude',
        model: 'claude-opus-5-6',
        effort: 'low',
      },
    };
    const onRetry = vi.fn().mockResolvedValue(true);
    render(HelpDecision, { run: helpRun({ models }), onRetry });

    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry).toHaveBeenLastCalledWith(null, null);

    await user.click(screen.getByRole('button', { name: 'Cambiar modelos' }));
    await waitLoaded();
    const effort = screen.getByLabelText('Esfuerzo para refuerzo');
    expect(effort).toHaveValue('low');
    await user.selectOptions(effort, 'high');
    expect(
      screen.getByText('Se usarán los modelos que has cambiado.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(onRetry.mock.calls.at(-1)?.[0].escalation).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    });
  });
});
