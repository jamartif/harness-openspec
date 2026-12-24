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
import { defaultModelLists } from '../test/fixtures';
import type { CliModels, ExecCli, ModelChoice, ModelsProblem } from './api';

const { listModelsMock } = vi.hoisted(() => ({ listModelsMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    listModels: listModelsMock,
  };
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function renderField(
  overrides: Partial<{
    role: 'redactar' | 'revisar' | 'implementar';
    choice: ModelChoice;
    error: string;
    errorId: string;
    hideLabels: boolean;
    disabled: boolean;
    onChange: (choice: ModelChoice) => void;
  }> = {},
) {
  const onChange = overrides.onChange ?? vi.fn();
  return {
    onChange,
    ...render(ModelFields, {
      role: overrides.role ?? 'redactar',
      choice: overrides.choice ?? { cli: 'claude', model: 'claude-opus-5-6' },
      error: overrides.error,
      errorId: overrides.errorId,
      cliId: 'cli-drafter',
      modelId: 'model-drafter',
      hideLabels: overrides.hideLabels,
      disabled: overrides.disabled,
      onChange,
    }),
  };
}

function listWith(
  cli: ExecCli,
  problem: ModelsProblem,
): CliModels[] {
  return defaultModelLists().map((entry) =>
    entry.cli === cli ? { ...entry, models: [], problem } : entry,
  );
}

beforeEach(() => {
  listModelsMock.mockReset();
  resetModels();
  listModelsMock.mockResolvedValue(defaultModelLists());
});

describe('ModelFields', () => {
  it('mientras carga sin lista muestra el modelo actual como única opción y Buscando modelos…', async () => {
    const pending = deferred<CliModels[]>();
    listModelsMock.mockReturnValueOnce(pending.promise);
    renderField({ choice: { cli: 'claude', model: 'claude-sonnet-5-6' } });

    const model = screen.getByLabelText('Modelo para redactar');
    expect(model).toHaveValue('claude-sonnet-5-6');
    expect(within(model).getAllByRole('option')).toHaveLength(1);
    expect(within(model).getByRole('option')).toHaveTextContent(
      'claude-sonnet-5-6',
    );
    expect(screen.getByRole('status')).toHaveTextContent('Buscando modelos…');

    await act(async () => {
      pending.resolve(defaultModelLists());
      await Promise.resolve();
    });

    await waitFor(() =>
      expect(screen.queryByText('Buscando modelos…')).not.toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    expect(select).toHaveValue('claude-sonnet-5-6');
    expect(within(select).getByRole('option', { name: 'Sonnet 5.6' })).toBeInTheDocument();
    expect((select as HTMLSelectElement).selectedOptions[0].textContent).toBe(
      'Sonnet 5.6',
    );
  });

  it('ofrece las cuatro CLI en el orden Claude, Codex, GitHub Copilot y OpenCode', async () => {
    renderField();
    const cli = screen.getByLabelText('CLI para redactar');
    const options = within(cli).getAllByRole('option');
    expect(options.map((option) => option.textContent)).toEqual([
      'Claude',
      'Codex',
      'GitHub Copilot',
      'OpenCode',
    ]);
    expect(options.map((option) => option.getAttribute('value'))).toEqual([
      'claude',
      'codex',
      'copilot',
      'opencode',
    ]);
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus 5.6' },
        ),
      ).toBeInTheDocument(),
    );
  });

  it('con la lista de Codex muestra los nombres sin agrupar', async () => {
    renderField({ choice: { cli: 'codex', model: 'gpt-5.2-codex' } });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'GPT-5.2-Codex' },
        ),
      ).toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    expect(
      [...select.querySelectorAll('option')].map((option) => option.textContent),
    ).toEqual(['GPT-5.2-Codex', 'GPT-5.1-Codex-Mini']);
    expect(select.querySelectorAll('optgroup')).toHaveLength(0);
    expect(select).toHaveValue('gpt-5.2-codex');
  });

  it('con la lista de GitHub Copilot muestra los nombres sin agrupar', async () => {
    renderField({ choice: { cli: 'copilot', model: 'auto' } });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Auto' },
        ),
      ).toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    expect(
      [...select.querySelectorAll('option')].map((option) => option.textContent),
    ).toEqual(['Auto']);
    expect(select.querySelectorAll('optgroup')).toHaveLength(0);
    expect(select).toHaveValue('auto');
  });

  it('con la lista de Claude muestra cada modelo por su nombre', async () => {
    renderField();
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus 5.6' },
        ),
      ).toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    expect(
      within(select).getByRole('option', { name: 'Sonnet 5.6' }),
    ).toBeInTheDocument();
    expect(select.querySelectorAll('optgroup')).toHaveLength(0);
    expect(select).toHaveValue('claude-opus-5-6');
  });

  it('con la lista de OpenCode agrupa por proveedor y muestra lo que va tras la primera barra', async () => {
    renderField({ choice: { cli: 'opencode', model: 'opencode-go/glm-5' } });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'glm-5' },
        ),
      ).toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    const groups = [...select.querySelectorAll('optgroup')];
    expect(groups.map((group) => group.label)).toEqual([
      'opencode-go',
      'otro-proveedor',
    ]);
    expect(
      [...groups[0].querySelectorAll('option')].map((option) => option.textContent),
    ).toEqual(['deepseek-v4.1-flash', 'glm-5']);
    expect(
      [...groups[1].querySelectorAll('option')].map((option) => option.textContent),
    ).toEqual(['modelo-x']);
    expect(select).toHaveValue('opencode-go/glm-5');
  });

  it('si el modelo guardado no está en la lista lo mantiene elegido como no disponible', async () => {
    const onChange = vi.fn();
    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    renderField({ choice: { cli: 'claude', model: 'modelo-viejo' }, onChange });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus 5.6' },
        ),
      ).toBeInTheDocument(),
    );

    const select = screen.getByLabelText('Modelo para redactar');
    const options = within(select).getAllByRole('option');
    expect(options[0]).toHaveTextContent('modelo-viejo (no disponible)');
    expect(select).toHaveValue('modelo-viejo');
    expect(onChange).not.toHaveBeenCalled();
  });

  it('sin modelo elegido muestra «Elige un modelo» como opción vacía seleccionada y no elige ninguno', async () => {
    const onChange = vi.fn();
    renderField({ choice: { cli: 'claude', model: '' }, onChange });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus 5.6' },
        ),
      ).toBeInTheDocument(),
    );

    const select = screen.getByLabelText('Modelo para redactar');
    const options = within(select).getAllByRole('option');
    expect(options[0]).toHaveTextContent('Elige un modelo');
    expect(select).toHaveValue('');
    expect((select as HTMLSelectElement).selectedIndex).toBe(0);
    expect(onChange).not.toHaveBeenCalled();
  });

  it.each<[ExecCli, ModelsProblem, string]>([
    ['claude', 'notInstalled', 'Claude no está instalado.'],
    ['claude', 'timeout', 'Claude ha tardado demasiado en responder.'],
    ['claude', 'failed', 'No se han podido detectar los modelos de Claude.'],
    ['codex', 'notInstalled', 'Codex no está instalado.'],
    ['copilot', 'timeout', 'GitHub Copilot ha tardado demasiado en responder.'],
    ['opencode', 'failed', 'No se han podido detectar los modelos de OpenCode.'],
  ])('con problem %s de %s muestra campo de texto, motivo y Volver a buscar', async (cli, problem, reason) => {
    const model = `${cli}-model`;
    listModelsMock.mockResolvedValueOnce(listWith(cli, problem));
    renderField({ choice: { cli, model } });

    const input = await screen.findByRole('textbox', {
      name: 'Modelo para redactar',
    });
    expect(input).toHaveValue(model);
    expect(screen.getByText(reason)).toBeInTheDocument();
    const retry = screen.getByRole('button', { name: 'Volver a buscar' });
    expect(retry).toHaveAttribute('type', 'button');
  });

  it('al reintentar mantiene el campo de texto y el botón Buscando… desactivado hasta recibir la lista', async () => {
    const user = userEvent.setup();
    listModelsMock.mockResolvedValueOnce(listWith('claude', 'timeout'));
    const pending = deferred<CliModels[]>();
    renderField({ choice: { cli: 'claude', model: 'claude-opus-5-6' } });

    const input = await screen.findByRole('textbox', {
      name: 'Modelo para redactar',
    });
    listModelsMock.mockReturnValueOnce(pending.promise);
    await user.click(screen.getByRole('button', { name: 'Volver a buscar' }));

    expect(listModelsMock).toHaveBeenCalledTimes(2);
    const busy = screen.getByRole('button', { name: 'Buscando…' });
    expect(busy).toBeDisabled();
    expect(
      screen.getByRole('textbox', { name: 'Modelo para redactar' }),
    ).toHaveValue('claude-opus-5-6');
    expect(input).toBeInTheDocument();

    await act(async () => {
      pending.resolve(defaultModelLists());
      await Promise.resolve();
    });

    await waitFor(() =>
      expect(
        screen.getByRole('combobox', { name: 'Modelo para redactar' }),
      ).toHaveValue('claude-opus-5-6'),
    );
    expect(screen.queryByRole('button', { name: 'Volver a buscar' })).not.toBeInTheDocument();
  });

  it('una CLI sin instalar no repite la consulta al montar otra vez y Volver a buscar sí', async () => {
    const user = userEvent.setup();
    listModelsMock.mockResolvedValue(listWith('copilot', 'notInstalled'));
    renderField({ choice: { cli: 'copilot', model: 'auto' } });

    expect(
      await screen.findByText('GitHub Copilot no está instalado.'),
    ).toBeInTheDocument();
    expect(listModelsMock).toHaveBeenCalledTimes(1);

    cleanup();
    renderField({ choice: { cli: 'copilot', model: 'auto' } });

    expect(
      await screen.findByText('GitHub Copilot no está instalado.'),
    ).toBeInTheDocument();
    expect(listModelsMock).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Volver a buscar' }));
    await waitFor(() => expect(listModelsMock).toHaveBeenCalledTimes(2));
  });

  it('si falla el comando entero muestra campo de texto con el motivo y permite reintentar', async () => {
    const user = userEvent.setup();
    listModelsMock.mockRejectedValueOnce(new Error('fallo'));
    renderField({ choice: { cli: 'opencode', model: '' } });

    const input = await screen.findByRole('textbox', {
      name: 'Modelo para redactar',
    });
    expect(input).toHaveValue('');
    expect(
      screen.getByText('No se han podido detectar los modelos de OpenCode.'),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole('combobox', { name: 'Modelo para redactar' }),
    ).not.toBeInTheDocument();

    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    await user.click(screen.getByRole('button', { name: 'Volver a buscar' }));
    await waitFor(() =>
      expect(
        screen.getByRole('combobox', { name: 'Modelo para redactar' }),
      ).toBeInTheDocument(),
    );
    expect(listModelsMock).toHaveBeenCalledTimes(2);
    expect(
      screen.getByRole('combobox', { name: 'Modelo para redactar' }),
    ).toHaveValue('');
  });

  it('desambigua nombres repetidos con el identificador entre paréntesis', async () => {
    listModelsMock.mockResolvedValueOnce([
      {
        cli: 'claude',
        models: [
          { id: 'modelo-a', name: 'Opus' },
          { id: 'modelo-b', name: 'Opus' },
        ],
        problem: null,
      },
      { cli: 'opencode', models: [], problem: 'notInstalled' },
    ]);
    renderField({ choice: { cli: 'claude', model: 'modelo-a' } });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus (modelo-a)' },
        ),
      ).toBeInTheDocument(),
    );
    const select = screen.getByLabelText('Modelo para redactar');
    expect(
      within(select).getByRole('option', { name: 'Opus (modelo-b)' }),
    ).toBeInTheDocument();
  });

  it('con hideLabels oculta las etiquetas con visually-hidden', async () => {
    renderField({ hideLabels: true });
    await waitFor(() =>
      expect(screen.queryByText('Buscando modelos…')).not.toBeInTheDocument(),
    );
    expect(screen.getByText('CLI para redactar')).toHaveClass('visually-hidden');
    expect(screen.getByText('Modelo para redactar')).toHaveClass(
      'visually-hidden',
    );
  });

  it('pinta el error dentro del campo del modelo y lo asocia con aria-describedby', async () => {
    renderField({ error: 'Escribe un modelo.', errorId: 'error-modelo' });
    await waitFor(() =>
      expect(
        within(screen.getByLabelText('Modelo para redactar')).getByRole(
          'option',
          { name: 'Opus 5.6' },
        ),
      ).toBeInTheDocument(),
    );
    const model = screen.getByLabelText('Modelo para redactar');
    const error = screen.getByText('Escribe un modelo.');
    expect(error).toHaveAttribute('id', 'error-modelo');
    expect(error).toHaveClass('field-error');
    expect(model).toHaveAttribute('aria-invalid', 'true');
    expect(model).toHaveAttribute('aria-describedby', 'error-modelo');
    expect(error.closest('.field')).toBe(model.closest('.field'));
  });
});
