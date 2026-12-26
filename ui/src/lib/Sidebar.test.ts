import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import Sidebar from './Sidebar.svelte';
import { makeProject, makeRunSummary } from '../test/fixtures';

describe('Sidebar', () => {
  it('muestra los proyectos y sus ejecuciones, y avisa cuál está activo', async () => {
    const user = userEvent.setup();
    const onSelectProject = vi.fn();
    const onSelectRun = vi.fn();
    const onAddProject = vi.fn();
    const onAgents = vi.fn();
    const projects = [
      makeProject({ id: 'p1', name: 'Tienda' }),
      makeProject({ id: 'p2', name: 'Blog' }),
    ];
    const now = new Date().toISOString();
    const runs = [
      makeRunSummary({
        id: 'r1',
        projectId: 'p1',
        request: 'Repositorio git anidado',
        phase: { name: 'awaitingSpec' },
        createdAt: now,
      }),
      makeRunSummary({
        id: 'r2',
        projectId: 'p2',
        request: 'Entrada del blog',
        phase: { name: 'drafting' },
        working: true,
        createdAt: now,
      }),
    ];

    render(Sidebar, {
      projects,
      runs,
      activeProjectId: 'p1',
      activeRunId: 'r2',
      onSelectProject,
      onSelectRun,
      onAddProject,
      onAgents,
    });

    expect(
      screen.getByRole('navigation', { name: 'Navegación principal' }),
    ).toBeInTheDocument();
    const tienda = screen.getByRole('button', { name: 'Tienda' });
    expect(tienda).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('button', { name: 'Blog' })).not.toHaveAttribute(
      'aria-current',
    );

    const waiting = screen.getByRole('button', {
      name: /Repositorio git anidado/,
    });
    expect(waiting).toHaveTextContent('Cambio, Revisa la propuesta');
    expect(waiting.querySelector('.run-dot')).toHaveAttribute(
      'data-state',
      'waiting',
    );
    const working = screen.getByRole('button', { name: /Entrada del blog/ });
    expect(working).toHaveTextContent('Cambio, Redacta la propuesta');
    expect(working).toHaveAttribute('aria-current', 'page');
    expect(
      screen.getByRole('button', { name: /Repositorio git anidado/ }),
    ).not.toHaveAttribute('aria-current');

    await user.click(screen.getByRole('button', { name: 'Blog' }));
    expect(onSelectProject).toHaveBeenCalledWith('p2');

    await user.click(waiting);
    expect(onSelectRun).toHaveBeenCalledWith('p1', 'r1');

    await user.click(screen.getByRole('button', { name: 'Añadir proyecto' }));
    expect(onAddProject).toHaveBeenCalledTimes(1);

    await user.click(
      screen.getByRole('button', { name: 'Agentes y cuentas' }),
    );
    expect(onAgents).toHaveBeenCalledTimes(1);
  });

  it('muestra todas las activas y solo las tres terminadas más recientes de cada proyecto', () => {
    const projects = [makeProject({ id: 'p1', name: 'Tienda' })];
    const now = new Date().toISOString();
    const runs = [
      makeRunSummary({
        id: 'f4',
        projectId: 'p1',
        request: 'Terminada 4',
        phase: { name: 'delivered' },
        createdAt: now,
      }),
      makeRunSummary({
        id: 'f3',
        projectId: 'p1',
        request: 'Terminada 3',
        phase: { name: 'delivered' },
        createdAt: now,
      }),
      makeRunSummary({
        id: 'w1',
        projectId: 'p1',
        request: 'En marcha',
        phase: { name: 'drafting' },
        working: true,
        createdAt: now,
      }),
      makeRunSummary({
        id: 'f2',
        projectId: 'p1',
        request: 'Terminada 2',
        phase: { name: 'discarded' },
        createdAt: now,
      }),
      makeRunSummary({
        id: 'paused',
        projectId: 'p1',
        request: 'En pausa',
        phase: { name: 'preparing' },
        working: false,
        createdAt: now,
      }),
      makeRunSummary({
        id: 'f1',
        projectId: 'p1',
        request: 'Terminada 1',
        phase: { name: 'delivered' },
        createdAt: now,
      }),
      makeRunSummary({
        id: 'other',
        projectId: 'p2',
        request: 'De otro proyecto',
        phase: { name: 'delivered' },
        createdAt: now,
      }),
    ];

    render(Sidebar, {
      projects,
      runs,
      activeProjectId: null,
      onSelectProject: vi.fn(),
      onAddProject: vi.fn(),
      onAgents: vi.fn(),
    });

    expect(screen.getByRole('button', { name: /Terminada 4/ })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Terminada 3/ })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Terminada 2/ })).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /Terminada 1/ }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: /En marcha/ })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /En pausa/ })).toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /De otro proyecto/ }),
    ).not.toBeInTheDocument();

    const list = document.querySelector('.run-list') as HTMLElement;
    const titles = Array.from(list.querySelectorAll('.run-title')).map(
      (element) => element.textContent?.trim(),
    );
    expect(titles).toEqual([
      'Terminada 4',
      'Terminada 3',
      'En marcha',
      'Terminada 2',
      'En pausa',
    ]);
  });

  it('dice que la petición es de un proyecto nuevo', () => {
    render(Sidebar, {
      projects: [makeProject({ id: 'p1', name: 'Tienda' })],
      runs: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          title: 'Primera versión',
          kind: 'project',
          phase: { name: 'awaitingResult' },
        }),
      ],
      activeProjectId: null,
      onSelectProject: vi.fn(),
      onAddProject: vi.fn(),
      onAgents: vi.fn(),
    });

    expect(
      screen.getByRole('button', { name: /Primera versión/ }),
    ).toHaveTextContent('Proyecto nuevo, Revisa el resultado');
  });

  it('titula con la propuesta cuando existe y conserva tipo y estado accesibles', () => {
    render(Sidebar, {
      projects: [makeProject({ id: 'p1', name: 'Tienda' })],
      runs: [
        makeRunSummary({
          id: 'r1',
          projectId: 'p1',
          request: 'Petición larga',
          title: 'Título propuesto',
          kind: 'bug',
          phase: { name: 'awaitingResult' },
          createdAt: new Date().toISOString(),
        }),
      ],
      activeProjectId: null,
      onSelectProject: vi.fn(),
      onAddProject: vi.fn(),
      onAgents: vi.fn(),
    });

    const button = screen.getByRole('button', { name: /Título propuesto/ });
    expect(button).toHaveTextContent('Bug, Revisa el resultado');
    expect(button).not.toHaveTextContent('Petición larga');
    expect(
      within(button).queryByText('Título propuesto'),
    ).toBeInTheDocument();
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
    expect(
      screen.getByRole('button', { name: 'Agentes y cuentas' }),
    ).toHaveAttribute('aria-current', 'page');
  });

  it('muestra Crear proyecto debajo de Añadir proyecto y avisa al pulsarlo', async () => {
    const user = userEvent.setup();
    const onAddProject = vi.fn();
    const onCreateProject = vi.fn();
    render(Sidebar, {
      projects: [],
      activeProjectId: null,
      onSelectProject: vi.fn(),
      onAddProject,
      onCreateProject,
      onAgents: vi.fn(),
    });

    const add = screen.getByRole('button', { name: 'Añadir proyecto' });
    const create = screen.getByRole('button', { name: 'Crear proyecto' });
    expect(
      add.compareDocumentPosition(create) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).not.toBe(0);
    await user.click(create);
    expect(onCreateProject).toHaveBeenCalledTimes(1);
  });

  it('se oculta en ventana estrecha si está cerrada y se muestra al abrirla', () => {
    const props = {
      projects: [makeProject({ id: 'p1', name: 'Tienda' })],
      activeProjectId: null,
      onSelectProject: vi.fn(),
      onAddProject: vi.fn(),
      onAgents: vi.fn(),
    };
    const view = render(Sidebar, { ...props, narrow: true, open: false });
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument();

    view.unmount();
    render(Sidebar, { ...props, narrow: true, open: true });
    expect(
      screen.getByRole('navigation', { name: 'Navegación principal' }),
    ).toBeInTheDocument();
  });
});
