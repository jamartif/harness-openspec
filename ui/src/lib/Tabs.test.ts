import { describe, expect, it, vi } from 'vitest';
import { render, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import Tabs from './Tabs.svelte';

const tabs = [
  { id: 'resumen', label: 'Resumen' },
  { id: 'tareas', label: 'Tareas (2)' },
  { id: 'documentos', label: 'Documentos' },
];

describe('Tabs', () => {
  it('sigue el patrón ARIA con ids de pestaña y panel', () => {
    const onSelect = vi.fn();
    const { container } = render(Tabs, {
      tabs,
      active: 'tareas',
      onSelect,
    });
    const tablist = within(container).getByRole('tablist');
    const buttons = within(tablist).getAllByRole('tab');
    expect(buttons).toHaveLength(3);
    expect(tablist).toHaveAttribute('aria-label', 'Pestañas');
    expect(buttons[0]).toHaveAttribute('id', 'tab-resumen');
    expect(buttons[0]).toHaveAttribute('aria-controls', 'panel-resumen');
    expect(buttons[1]).toHaveAttribute('id', 'tab-tareas');
    expect(buttons[1]).toHaveAttribute('aria-controls', 'panel-tareas');
    expect(buttons[1]).toHaveAttribute('aria-selected', 'true');
    expect(buttons[0]).toHaveAttribute('aria-selected', 'false');
  });

  it('usa roving tabindex y selecciona al pulsar', async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    const { container } = render(Tabs, {
      tabs,
      active: 'resumen',
      onSelect,
    });
    const buttons = within(container).getAllByRole('tab');
    expect(buttons[0]).toHaveAttribute('tabindex', '0');
    expect(buttons[1]).toHaveAttribute('tabindex', '-1');
    expect(buttons[2]).toHaveAttribute('tabindex', '-1');

    await user.click(buttons[2]);
    expect(onSelect).toHaveBeenCalledWith('documentos');
  });

  it('mueve el foco y selecciona con flechas, Inicio y Fin', async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    const { container } = render(Tabs, {
      tabs,
      active: 'resumen',
      onSelect,
    });
    const buttons = within(container).getAllByRole('tab');

    buttons[0].focus();
    await user.keyboard('{ArrowRight}');
    expect(onSelect).toHaveBeenLastCalledWith('tareas');
    expect(buttons[1]).toHaveFocus();

    await user.keyboard('{ArrowLeft}');
    expect(onSelect).toHaveBeenLastCalledWith('resumen');
    expect(buttons[0]).toHaveFocus();

    await user.keyboard('{ArrowLeft}');
    expect(onSelect).toHaveBeenLastCalledWith('documentos');
    expect(buttons[2]).toHaveFocus();

    await user.keyboard('{Home}');
    expect(onSelect).toHaveBeenLastCalledWith('resumen');
    expect(buttons[0]).toHaveFocus();

    await user.keyboard('{End}');
    expect(onSelect).toHaveBeenLastCalledWith('documentos');
    expect(buttons[2]).toHaveFocus();
  });

  it('si la pestaña activa no existe deja enfocable la primera', () => {
    const { container } = render(Tabs, {
      tabs,
      active: 'no-existe',
      onSelect: vi.fn(),
    });
    const buttons = within(container).getAllByRole('tab');
    expect(buttons[0]).toHaveAttribute('tabindex', '0');
    expect(buttons[1]).toHaveAttribute('tabindex', '-1');
  });
});
