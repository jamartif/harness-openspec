import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';

const { listProjectsMock } = vi.hoisted(() => ({
  listProjectsMock: vi.fn(),
}));

vi.mock('./lib/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./lib/api')>();
  return {
    ...actual,
    listProjects: listProjectsMock,
  };
});

import App from './App.svelte';

beforeEach(() => {
  listProjectsMock.mockReset();
  listProjectsMock.mockResolvedValue([]);
});

describe('marco de la ventana', () => {
  it('reserva una fila de arrastre de 28px y un contenedor de pantalla sin relleno', async () => {
    const { container } = render(App);
    await screen.findByRole('heading', {
      name: 'Cambia tus proyectos sin usar la terminal',
    });

    const shell = container.querySelector('.app-shell');
    expect(shell).not.toBeNull();
    const titlebar = container.querySelector('[data-tauri-drag-region]');
    expect(titlebar).not.toBeNull();
    expect(titlebar).toHaveClass('titlebar');
    expect(titlebar).toHaveAttribute('aria-hidden', 'true');
    expect(titlebar?.parentElement?.classList.contains('app-shell')).toBe(
      true,
    );

    const main = screen.getByRole('main');
    expect(main).toHaveClass('content');
    expect(main).not.toHaveClass('screen-legacy');
    expect(main.querySelector('.screen-host')).not.toBeNull();
  });
});
