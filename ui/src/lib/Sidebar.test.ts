import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import Sidebar from './Sidebar.svelte';
import { makeProject } from '../test/fixtures';

describe('Sidebar', () => {
  it('muestra los proyectos, añadir y agentes, y avisa cuál está activo', async () => {
    const user = userEvent.setup();
    const onSelectProject = vi.fn();
    const onAddProject = vi.fn();
    const onAgents = vi.fn();
    const projects = [
      makeProject({ id: 'p1', name: 'Tienda' }),
      makeProject({ id: 'p2', name: 'Blog' }),
    ];

    render(Sidebar, {
      projects,
      activeProjectId: 'p1',
      onSelectProject,
      onAddProject,
      onAgents,
    });

    expect(screen.getByRole('navigation', { name: 'Navegación principal' })).toBeInTheDocument();
    const tienda = screen.getByRole('button', { name: 'Tienda' });
    expect(tienda).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('button', { name: 'Blog' })).not.toHaveAttribute(
      'aria-current',
    );

    await user.click(screen.getByRole('button', { name: 'Blog' }));
    expect(onSelectProject).toHaveBeenCalledWith('p2');

    await user.click(screen.getByRole('button', { name: 'Añadir proyecto' }));
    expect(onAddProject).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole('button', { name: 'Agentes' }));
    expect(onAgents).toHaveBeenCalledTimes(1);
  });

  it('desactiva Añadir proyecto mientras se añade y marca Agentes activo', () => {
    render(Sidebar, {
      projects: [],
      activeProjectId: null,
      agentsActive: true,
      adding: true,
      onSelectProject: vi.fn(),
      onAddProject: vi.fn(),
      onAgents: vi.fn(),
    });

    expect(screen.getByText('Todavía no hay proyectos.')).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Añadir proyecto' }),
    ).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Agentes' })).toHaveAttribute(
      'aria-current',
      'page',
    );
  });
});
