import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import NewProject from './NewProject.svelte';
import { makeProject } from '../test/fixtures';
import type { Project } from './api';

const { pickFolderMock, createProjectMock } = vi.hoisted(() => ({
  pickFolderMock: vi.fn(),
  createProjectMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    pickFolder: pickFolderMock,
    createProject: createProjectMock,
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

beforeEach(() => {
  pickFolderMock.mockReset();
  createProjectMock.mockReset();
});

describe('NewProject', () => {
  it('muestra el formulario con nombre, carpeta, ruta final y botones', async () => {
    const user = userEvent.setup();
    render(NewProject, { onCreated: vi.fn(), onCancel: vi.fn() });

    expect(
      screen.getByRole('heading', { name: 'Crear proyecto', level: 1 }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'La app crea la carpeta y un repositorio git con un primer commit. Después cuentas qué quieres construir.',
      ),
    ).toBeInTheDocument();
    const name = screen.getByLabelText('Nombre');
    const folder = screen.getByLabelText('Carpeta donde crearlo');
    expect(name).toHaveValue('');
    expect(folder).toHaveValue('');
    expect(screen.getByRole('button', { name: 'Elegir carpeta' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Crear proyecto' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument();

    pickFolderMock.mockResolvedValueOnce('/tmp/proyectos');
    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    expect(folder).toHaveValue('/tmp/proyectos');
    await user.type(name, 'Mi Proyecto');
    expect(screen.getByText('Se creará /tmp/proyectos/Mi Proyecto')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Crear proyecto' })).not.toBeDisabled();
  });

  it('cancelar el selector de carpeta no muestra error ni rellena la carpeta', async () => {
    const user = userEvent.setup();
    render(NewProject, { onCreated: vi.fn(), onCancel: vi.fn() });
    pickFolderMock.mockResolvedValueOnce(null);

    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));

    await waitFor(() => expect(pickFolderMock).toHaveBeenCalledTimes(1));
    expect(screen.getByLabelText('Carpeta donde crearlo')).toHaveValue('');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('crea con el nombre recortado y avisa del proyecto creado', async () => {
    const user = userEvent.setup();
    const project = makeProject({ id: 'p9', name: 'Mi Proyecto', fresh: true });
    const onCreated = vi.fn();
    pickFolderMock.mockResolvedValueOnce('/tmp/proyectos');
    createProjectMock.mockResolvedValueOnce(project);
    render(NewProject, { onCreated, onCancel: vi.fn() });

    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    await user.type(screen.getByLabelText('Nombre'), '  Mi Proyecto  ');
    await user.click(screen.getByRole('button', { name: 'Crear proyecto' }));

    await waitFor(() =>
      expect(createProjectMock).toHaveBeenCalledWith('/tmp/proyectos', 'Mi Proyecto'),
    );
    expect(onCreated).toHaveBeenCalledWith(project);
  });

  it('un doble clic mientras crea no pide dos proyectos', async () => {
    const user = userEvent.setup();
    const pending = deferred<Project>();
    const onCreated = vi.fn();
    pickFolderMock.mockResolvedValueOnce('/tmp/proyectos');
    createProjectMock.mockReturnValueOnce(pending.promise);
    render(NewProject, { onCreated, onCancel: vi.fn() });

    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    await user.type(screen.getByLabelText('Nombre'), 'Tienda');
    const submit = screen.getByRole('button', { name: 'Crear proyecto' });
    await user.click(submit);
    expect(createProjectMock).toHaveBeenCalledTimes(1);
    expect(submit).toBeDisabled();
    await user.click(submit);
    expect(createProjectMock).toHaveBeenCalledTimes(1);

    const project = makeProject({ id: 'p9', name: 'Tienda', fresh: true });
    pending.resolve(project);
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(project));
  });

  it('si falla muestra el error en el formulario y conserva lo escrito', async () => {
    const user = userEvent.setup();
    const onCreated = vi.fn();
    pickFolderMock.mockResolvedValueOnce('/tmp/proyectos');
    createProjectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Ya existe una carpeta con contenido en ese nombre.',
    });
    render(NewProject, { onCreated, onCancel: vi.fn() });

    await user.click(screen.getByRole('button', { name: 'Elegir carpeta' }));
    await user.type(screen.getByLabelText('Nombre'), 'Tienda');
    await user.click(screen.getByRole('button', { name: 'Crear proyecto' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      'Ya existe una carpeta con contenido en ese nombre.',
    );
    expect(screen.getByLabelText('Nombre')).toHaveValue('Tienda');
    expect(screen.getByLabelText('Carpeta donde crearlo')).toHaveValue(
      '/tmp/proyectos',
    );
    expect(
      screen.getByText('Se creará /tmp/proyectos/Tienda'),
    ).toBeInTheDocument();
    expect(onCreated).not.toHaveBeenCalled();
  });

  it('cancelar avisa para volver a la vista anterior', async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();
    render(NewProject, { onCreated: vi.fn(), onCancel });

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
