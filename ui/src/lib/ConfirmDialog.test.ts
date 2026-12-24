import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import ConfirmDialog from './ConfirmDialog.svelte';

function bodySnippet(text: string) {
  return createRawSnippet(() => ({
    render: () => `<p>${text}</p>`,
  }));
}

describe('ConfirmDialog', () => {
  it('abre un diálogo modal con título, cuerpo y acciones', () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(ConfirmDialog, {
      open: true,
      title: '¿Descartar la ejecución?',
      confirmLabel: 'Descartar',
      danger: true,
      onConfirm,
      onCancel,
      children: bodySnippet('Se borra el trabajo no entregado.'),
    });

    const dialog = screen.getByRole('dialog');
    expect(dialog).toHaveAttribute('open');
    expect(dialog).toHaveTextContent('¿Descartar la ejecución?');
    expect(dialog).toHaveTextContent('Se borra el trabajo no entregado.');

    fireEvent.click(screen.getByRole('button', { name: 'Descartar' }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('no muestra nada cuando está cerrado', () => {
    render(ConfirmDialog, {
      open: false,
      title: 'Título',
      onConfirm: vi.fn(),
      onCancel: vi.fn(),
    });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('desactiva los botones mientras está ocupado y muestra el error', () => {
    render(ConfirmDialog, {
      open: true,
      title: 'Confirmar',
      confirmLabel: 'Descartar',
      busy: true,
      error: 'No se pudo descartar.',
      onConfirm: vi.fn(),
      onCancel: vi.fn(),
    });

    const dialog = screen.getByRole('dialog');
    expect(screen.getByRole('button', { name: 'Descartar' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudo descartar.');

    fireEvent(
      dialog,
      new Event('cancel', { cancelable: true, bubbles: true }),
    );
    expect(dialog).toBeInTheDocument();
  });

  it('cancela con Escape cuando no está ocupado', () => {
    const onCancel = vi.fn();
    render(ConfirmDialog, {
      open: true,
      title: 'Confirmar',
      onConfirm: vi.fn(),
      onCancel,
    });
    const dialog = screen.getByRole('dialog');
    const event = new Event('cancel', { cancelable: true, bubbles: true });
    fireEvent(dialog, event);
    expect(event.defaultPrevented).toBe(true);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('pinta como texto el HTML del título y del error', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(ConfirmDialog, {
      open: true,
      title: `Título ${payload}`,
      error: `Error ${payload}`,
      onConfirm: vi.fn(),
      onCancel: vi.fn(),
    });
    expect(screen.getByText(`Título ${payload}`)).toBeInTheDocument();
    expect(screen.getByText(`Error ${payload}`)).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });
});
