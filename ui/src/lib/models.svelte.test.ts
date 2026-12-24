import { beforeEach, describe, expect, it, vi } from 'vitest';
import { defaultModelLists } from '../test/fixtures';
import type { CliModels } from './api';

const { listModelsMock } = vi.hoisted(() => ({ listModelsMock: vi.fn() }));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    listModels: listModelsMock,
  };
});

import {
  loadModels,
  modelsState,
  reloadModels,
  resetModels,
} from './models.svelte';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  listModelsMock.mockReset();
  resetModels();
});

describe('estado compartido de modelos', () => {
  it('una sola consulta en curso y no repite si ya terminó bien en todas las CLI', async () => {
    const pending = deferred<CliModels[]>();
    listModelsMock.mockReturnValueOnce(pending.promise);

    const first = loadModels();
    const second = loadModels();
    expect(modelsState.loading).toBe(true);
    expect(listModelsMock).toHaveBeenCalledTimes(1);

    pending.resolve(defaultModelLists());
    await Promise.all([first, second]);

    expect(modelsState.loading).toBe(false);
    expect(modelsState.clis).toEqual(defaultModelLists());
    expect(modelsState.commandFailed).toBe(false);

    await loadModels();
    expect(listModelsMock).toHaveBeenCalledTimes(1);
  });

  it('da por resuelta una CLI con problem notInstalled, pero Volver a buscar la consulta', async () => {
    const lists = defaultModelLists().map((entry) =>
      entry.cli === 'copilot'
        ? { ...entry, models: [], problem: 'notInstalled' as const }
        : entry,
    );
    listModelsMock.mockResolvedValue(lists);

    await loadModels();
    expect(listModelsMock).toHaveBeenCalledTimes(1);
    expect(modelsState.clis.find((item) => item.cli === 'copilot')?.problem).toBe(
      'notInstalled',
    );

    await loadModels();
    expect(listModelsMock).toHaveBeenCalledTimes(1);

    await reloadModels();
    expect(listModelsMock).toHaveBeenCalledTimes(2);
  });

  it('marca commandFailed al fallar el comando, conserva las listas y solo lo limpia al terminar bien', async () => {
    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    await loadModels();
    const previous = modelsState.clis;

    listModelsMock.mockRejectedValueOnce(new Error('fallo'));
    await reloadModels();

    expect(modelsState.commandFailed).toBe(true);
    expect(modelsState.loading).toBe(false);
    expect(modelsState.clis).toBe(previous);

    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    await reloadModels();

    expect(modelsState.commandFailed).toBe(false);
    expect(modelsState.clis).toEqual(defaultModelLists());
  });

  it('conserva los modelos de una CLI que vuelve con problem', async () => {
    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    await loadModels();

    const next = defaultModelLists();
    next[0] = { cli: 'claude', models: [], problem: 'timeout' };
    const opencodeIndex = next.findIndex((item) => item.cli === 'opencode');
    next[opencodeIndex] = {
      cli: 'opencode',
      models: [{ id: 'otro-proveedor/modelo-x', name: 'otro-proveedor/modelo-x' }],
      problem: null,
    };
    listModelsMock.mockResolvedValueOnce(next);
    await reloadModels();

    const claude = modelsState.clis.find((item) => item.cli === 'claude');
    expect(claude?.models).toEqual([
      { id: 'claude-opus-5-6', name: 'Opus 5.6' },
      { id: 'claude-sonnet-5-6', name: 'Sonnet 5.6' },
    ]);
    expect(modelsState.clis.find((item) => item.cli === 'opencode')?.models).toEqual(
      [{ id: 'otro-proveedor/modelo-x', name: 'otro-proveedor/modelo-x' }],
    );
  });

  it('si el comando falló, loadModels vuelve a consultar y limpia el fallo al terminar bien', async () => {
    listModelsMock.mockRejectedValueOnce(new Error('fallo'));
    await loadModels();
    expect(modelsState.commandFailed).toBe(true);
    expect(modelsState.clis).toEqual([]);

    listModelsMock.mockResolvedValueOnce(defaultModelLists());
    await loadModels();

    expect(listModelsMock).toHaveBeenCalledTimes(2);
    expect(modelsState.commandFailed).toBe(false);
    expect(modelsState.clis).toEqual(defaultModelLists());

    await loadModels();
    expect(listModelsMock).toHaveBeenCalledTimes(2);
  });
});
