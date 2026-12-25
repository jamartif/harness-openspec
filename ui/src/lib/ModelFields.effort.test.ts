import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  act,
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import ModelFields from './ModelFields.svelte';
import { resetModels } from './models.svelte';
import type { CliModels, ExecCli, ModelChoice } from './api';

const { listModelsMock } = vi.hoisted(() => ({ listModelsMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return { ...actual, listModels: listModelsMock };
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

function lists(): CliModels[] {
  return [
    {
      cli: 'claude',
      models: [
        {
          id: 'opus',
          name: 'Opus',
          efforts: ['low', 'medium', 'high', 'xhigh', 'max', 'none', 'minimal', 'thinking'],
          defaultEffort: 'medium',
        },
        {
          id: 'sonnet',
          name: 'Sonnet',
          efforts: ['low', 'high'],
          defaultEffort: 'low',
        },
        { id: 'sin-niveles', name: 'Sin niveles', efforts: [], defaultEffort: null },
        { id: 'niveles-desconocidos', name: 'Desconocido', efforts: null, defaultEffort: null },
      ],
      problem: null,
    },
    {
      cli: 'codex',
      models: [
        { id: 'gpt', name: 'GPT', efforts: ['low', 'high'], defaultEffort: 'low' },
      ],
      problem: null,
    },
    {
      cli: 'copilot',
      models: [{ id: 'auto', name: 'Auto', efforts: null, defaultEffort: null }],
      problem: null,
    },
    {
      cli: 'opencode',
      models: [{ id: 'opencode-go/glm-5', name: 'glm-5', efforts: ['low', 'high'], defaultEffort: null }],
      problem: null,
    },
  ];
}

function renderField(initial: ModelChoice, extra: {
  role?: 'redactar' | 'revisar' | 'implementar' | 'refuerzo';
  hideLabels?: boolean;
  disabled?: boolean;
  effortId?: string;
} = {}) {
  let current = { ...initial };
  const onChange = vi.fn();
  let view: ReturnType<typeof render>;
  const props = (choice: ModelChoice) => ({
    role: extra.role ?? ('redactar' as const),
    choice,
    cliId: 'cli-field',
    modelId: 'model-field',
    effortId: extra.effortId,
    hideLabels: extra.hideLabels,
    disabled: extra.disabled,
    onChange,
  });
  view = render(ModelFields, props(current));
  onChange.mockImplementation((next: ModelChoice) => {
    current = next;
    void view.rerender(props(current));
  });
  return {
    onChange,
    view,
    get choice() {
      return current;
    },
  };
}

async function loaded() {
  await waitFor(() =>
    expect(screen.queryByText('Buscando modelos…')).not.toBeInTheDocument(),
  );
}

beforeEach(() => {
  listModelsMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(lists());
});

describe('ModelFields: selector de esfuerzo', () => {
  it('ofrece los niveles en el orden recibido con sus etiquetas y el del modelo', async () => {
    renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('high');
    expect(
      within(effort)
        .getAllByRole('option')
        .map((option) => option.textContent),
    ).toEqual([
      'El del modelo (medio)',
      'Bajo',
      'Medio',
      'Alto',
      'Muy alto',
      'Máximo',
      'Ninguno',
      'Mínimo',
      'thinking',
    ]);
  });

  it('con las etiquetas ocultas cada opción dice que es el esfuerzo', async () => {
    renderField(
      { cli: 'claude', model: 'opus', effort: 'high' },
      { hideLabels: true },
    );
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(
      within(effort)
        .getAllByRole('option')
        .slice(0, 2)
        .map((option) => option.textContent),
    ).toEqual(['Esfuerzo: el del modelo (medio)', 'Esfuerzo: bajo']);
    expect(screen.getByText('Esfuerzo para redactar')).toHaveClass(
      'visually-hidden',
    );
  });

  it('respeta disabled y usa el id recibido o lo deriva del modelo', async () => {
    const first = renderField(
      { cli: 'claude', model: 'opus' },
      { effortId: 'mi-esfuerzo', disabled: true },
    );
    await loaded();
    const explicit = screen.getByLabelText('Esfuerzo para redactar');
    expect(explicit).toHaveAttribute('id', 'mi-esfuerzo');
    expect(explicit).toBeDisabled();
    first.view.unmount();

    renderField({ cli: 'claude', model: 'opus' }, { disabled: true });
    await loaded();
    const derived = screen.getByLabelText('Esfuerzo para redactar');
    expect(derived).toHaveAttribute('id', 'model-field-effort');
    expect(derived).toBeDisabled();
    expect(screen.getByLabelText('CLI para redactar')).toBeDisabled();
    expect(screen.getByLabelText('Modelo para redactar')).toBeDisabled();
  });

  it('parte de «El del modelo» y lo completa cuando la lista llega tarde', async () => {
    const pending = deferred<CliModels[]>();
    listModelsMock.mockReturnValueOnce(pending.promise);
    renderField({ cli: 'claude', model: 'opus' });

    await act(async () => {
      pending.resolve(lists());
      await Promise.resolve();
    });
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('');
    expect(
      (effort as HTMLSelectElement).selectedOptions[0].textContent,
    ).toBe('El del modelo (medio)');
  });

  it('muestra el valor guardado cuando las listas llegan después de pintar', async () => {
    const pending = deferred<CliModels[]>();
    listModelsMock.mockReturnValueOnce(pending.promise);
    renderField({ cli: 'claude', model: 'opus', effort: 'xhigh' });

    const early = screen.getByLabelText('Esfuerzo para redactar');
    expect(early).toHaveValue('xhigh');
    expect(within(early).getByRole('option', { name: 'Muy alto' })).toBeInTheDocument();

    await act(async () => {
      pending.resolve(lists());
      await Promise.resolve();
    });
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('xhigh');
    expect((effort as HTMLSelectElement).selectedOptions[0].textContent).toBe(
      'Muy alto',
    );
    expect(
      within(effort).queryByRole('option', { name: /no disponible/ }),
    ).not.toBeInTheDocument();
  });

  it.each([
    ['sin-niveles', 'Sin niveles'],
    ['niveles-desconocidos', 'Desconocido'],
  ])('no muestra el selector sin niveles ni esfuerzo guardado (%s)', async (model) => {
    renderField({ cli: 'claude', model });
    await loaded();
    expect(
      screen.queryByLabelText('Esfuerzo para redactar'),
    ).not.toBeInTheDocument();
  });

  it('conserva un esfuerzo guardado que no está en los niveles conocidos como no disponible', async () => {
    renderField({ cli: 'claude', model: 'sonnet', effort: 'max' });
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('max');
    expect(
      within(effort).getByRole('option', { name: 'Máximo (no disponible)' }),
    ).toBeInTheDocument();
  });

  it('con niveles desconocidos mantiene el esfuerzo guardado sin marcarlo no disponible', async () => {
    renderField({
      cli: 'claude',
      model: 'niveles-desconocidos',
      effort: 'max',
    });
    await loaded();

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('max');
    expect(
      within(effort).getByRole('option', { name: 'Máximo' }),
    ).toBeInTheDocument();
    expect(within(effort).queryByText(/no disponible/)).not.toBeInTheDocument();
  });

  it('al cambiar a otro modelo conserva el esfuerzo si lo admite y no avisa', async () => {
    const user = userEvent.setup();
    const field = renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'sonnet',
    );
    await waitFor(() =>
      expect(field.onChange).toHaveBeenLastCalledWith({
        cli: 'claude',
        model: 'sonnet',
        effort: 'high',
      }),
    );
    expect(field.choice).toEqual({
      cli: 'claude',
      model: 'sonnet',
      effort: 'high',
    });
    expect(
      screen.getByLabelText('Esfuerzo para redactar'),
    ).toHaveValue('high');
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
  });

  it.each([
    ['sin-niveles', 'Sin niveles no admite el esfuerzo «Alto»: se usará el del modelo.'],
    [
      'niveles-desconocidos',
      'No se sabe si Desconocido admite el esfuerzo «Alto»: se usará el del modelo.',
    ],
  ])('al cambiar de modelo reinicia el esfuerzo y avisa (%s)', async (model, warning) => {
    const user = userEvent.setup();
    const field = renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      model,
    );
    await waitFor(() => expect(field.onChange).toHaveBeenCalledTimes(1));
    expect(field.onChange.mock.calls[0][0]).toEqual({
      cli: 'claude',
      model,
    });
    expect(field.onChange.mock.calls[0][0]).not.toHaveProperty('effort');
    expect(screen.getByRole('status')).toHaveTextContent(warning);

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'opus',
    );
    await waitFor(() =>
      expect(screen.queryByRole('status')).not.toBeInTheDocument(),
    );
  });

  it('al cambiar de CLI recupera el modelo recordado con su esfuerzo y sin aviso', async () => {
    const user = userEvent.setup();
    const field = renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(screen.getByLabelText('CLI para redactar'), 'codex');
    await waitFor(() =>
      expect(field.onChange).toHaveBeenLastCalledWith({
        cli: 'codex',
        model: '',
      }),
    );
    expect(field.onChange.mock.calls[0][0]).not.toHaveProperty('effort');
    expect(
      screen.queryByLabelText('Esfuerzo para redactar'),
    ).not.toBeInTheDocument();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'gpt',
    );
    const codexEffort = screen.getByLabelText('Esfuerzo para redactar');
    expect(codexEffort).toHaveValue('');
    await user.selectOptions(codexEffort, 'high');
    await waitFor(() =>
      expect(field.onChange).toHaveBeenLastCalledWith({
        cli: 'codex',
        model: 'gpt',
        effort: 'high',
      }),
    );

    await user.selectOptions(
      screen.getByLabelText('CLI para redactar'),
      'claude',
    );
    await waitFor(() =>
      expect(field.onChange).toHaveBeenLastCalledWith({
        cli: 'claude',
        model: 'opus',
        effort: 'high',
      }),
    );
    await waitFor(() =>
      expect(
        screen.getByLabelText('Esfuerzo para redactar'),
      ).toHaveValue('high'),
    );
    expect(screen.queryByRole('status')).not.toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText('CLI para redactar'), 'codex');
    await waitFor(() =>
      expect(field.onChange).toHaveBeenLastCalledWith({
        cli: 'codex',
        model: 'gpt',
        effort: 'high',
      }),
    );
    expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue('high');
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
  });

  it('al elegir «El del modelo» no envía esfuerzo vacío y el siguiente cambio quita el aviso', async () => {
    const user = userEvent.setup();
    const field = renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(
      screen.getByLabelText('Esfuerzo para redactar'),
      '',
    );
    await waitFor(() => expect(field.onChange).toHaveBeenCalledTimes(1));
    expect(field.onChange.mock.calls[0][0]).toEqual({
      cli: 'claude',
      model: 'opus',
    });
    expect(field.onChange.mock.calls[0][0]).not.toHaveProperty('effort');
  });

  it('el aviso desaparece al cambiar el esfuerzo o la CLI', async () => {
    const user = userEvent.setup();
    renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'sin-niveles',
    );
    expect(screen.getByRole('status')).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText('CLI para redactar'), 'codex');
    await waitFor(() =>
      expect(screen.queryByRole('status')).not.toBeInTheDocument(),
    );
  });

  it('el aviso desaparece al cambiar el esfuerzo', async () => {
    const user = userEvent.setup();
    renderField({ cli: 'claude', model: 'opus', effort: 'high' });
    await loaded();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'sin-niveles',
    );
    expect(screen.getByRole('status')).toBeInTheDocument();

    await user.selectOptions(
      screen.getByLabelText('Modelo para redactar'),
      'opus',
    );
    await waitFor(() =>
      expect(screen.queryByRole('status')).not.toBeInTheDocument(),
    );
    await user.selectOptions(
      screen.getByLabelText('Esfuerzo para redactar'),
      'low',
    );
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
  });

  it('los ids del esfuerzo no se repiten entre elecciones', async () => {
    renderField({ cli: 'claude', model: 'opus' });
    await loaded();
    cleanup();
    const one = render(ModelFields, {
      role: 'redactar',
      choice: { cli: 'claude', model: 'opus' },
      cliId: 'a-cli',
      modelId: 'a-model',
      effortId: 'a-effort',
      onChange: vi.fn(),
    });
    const two = render(ModelFields, {
      role: 'revisar',
      choice: { cli: 'claude', model: 'opus' },
      cliId: 'b-cli',
      modelId: 'b-model',
      effortId: 'b-effort',
      onChange: vi.fn(),
    });
    await loaded();
    const ids = [
      screen.getByLabelText('Esfuerzo para redactar').id,
      screen.getByLabelText('Esfuerzo para revisar').id,
    ];
    expect(new Set(ids).size).toBe(2);
    one.unmount();
    two.unmount();
  });
});
