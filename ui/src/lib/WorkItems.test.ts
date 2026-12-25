import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { makeProject } from '../test/fixtures';
import type {
  ImportedWorkItem,
  Project,
  WorkItem,
  WorkItemProvider,
  WorkItemSummary,
  WorkItemsStatus,
} from './api';

const {
  statusMock,
  connectMock,
  disconnectMock,
  searchMock,
  getItemMock,
} = vi.hoisted(() => ({
  statusMock: vi.fn(),
  connectMock: vi.fn(),
  disconnectMock: vi.fn(),
  searchMock: vi.fn(),
  getItemMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    workItemsStatus: statusMock,
    connectWorkItems: connectMock,
    disconnectWorkItems: disconnectMock,
    searchWorkItems: searchMock,
    getWorkItem: getItemMock,
  };
});

import WorkItems from './WorkItems.svelte';

const azureConnected: WorkItemsStatus = {
  configured: {
    label: 'org/proyecto',
    webUrl: 'https://dev.azure.com/org/proyecto',
    email: null,
  },
  hasToken: true,
  suggestedUrl: null,
};

const azureDisconnected: WorkItemsStatus = {
  configured: null,
  hasToken: false,
  suggestedUrl: 'https://dev.azure.com/org/proyecto',
};

const jiraConnected: WorkItemsStatus = {
  configured: {
    label: 'equipo/PROJ',
    webUrl: 'https://equipo.atlassian.net/browse/PROJ',
    email: 'ana@example.com',
  },
  hasToken: true,
  suggestedUrl: null,
};

const jiraDisconnected: WorkItemsStatus = {
  configured: null,
  hasToken: false,
  suggestedUrl: 'https://equipo.atlassian.net/browse/PROJ',
};

function summary(
  overrides: Partial<WorkItemSummary> = {},
): WorkItemSummary {
  return {
    id: 42,
    key: '#42',
    title: 'El envío falla',
    itemType: 'Bug',
    state: 'Active',
    assignedTo: 'Ana',
    suggestedKind: 'bug',
    webUrl: 'https://dev.azure.com/org/proyecto/_workitems/edit/42',
    ...overrides,
  };
}

function jiraSummary(
  overrides: Partial<WorkItemSummary> = {},
): WorkItemSummary {
  return summary({
    key: 'PROJ-12',
    webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
    ...overrides,
  });
}

function workItem(overrides: Partial<WorkItem> = {}): WorkItem {
  return {
    provider: 'azuredevops',
    id: 42,
    key: '#42',
    title: 'El envío falla',
    itemType: 'Bug',
    state: 'Active',
    assignedTo: 'Ana',
    suggestedKind: 'bug',
    description: 'Falla al pagar.',
    reproSteps: '1. Abre el carrito\n2. Pulsa pagar',
    acceptanceCriteria: 'Debe pagar.',
    tags: ['envío'],
    webUrl: 'https://dev.azure.com/org/proyecto/_workitems/edit/42',
    links: [{ label: 'Foro', url: 'https://example.com/hilo' }],
    attachments: [
      { name: 'captura.png', sizeBytes: 1024 },
      { name: 'consola.txt', sizeBytes: null },
    ],
    ...overrides,
  };
}

function imported(overrides: Partial<WorkItem> = {}): ImportedWorkItem {
  const item = workItem(overrides);
  return {
    item,
    requestText: `${item.key} (${item.itemType}): ${item.title}\n\n${item.description}`,
  };
}

function renderPanel(
  options: {
    provider?: WorkItemProvider;
    project?: Project;
    currentDraft?: string;
    onImport?: (value: ImportedWorkItem) => void;
    onStatusChange?: (status: WorkItemsStatus) => void;
    onClose?: () => void;
  } = {},
) {
  const provider = options.provider ?? 'azuredevops';
  const project = options.project ?? makeProject({ id: 'p1' });
  const onImport = options.onImport ?? vi.fn();
  const onStatusChange = options.onStatusChange ?? vi.fn();
  const onClose = options.onClose ?? vi.fn();
  const view = render(WorkItems, {
    provider,
    project,
    currentDraft: options.currentDraft ?? '',
    onImport,
    onStatusChange,
    onClose,
  });
  return { ...view, provider, project, onImport, onStatusChange, onClose };
}

beforeEach(() => {
  statusMock.mockReset();
  connectMock.mockReset();
  disconnectMock.mockReset();
  searchMock.mockReset();
  getItemMock.mockReset();
});

describe('WorkItems: conexión', () => {
  it('propone la dirección del remoto, guarda el token trimado y entra al explorador', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureDisconnected);
    connectMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    const { onStatusChange } = renderPanel();

    const url = await screen.findByLabelText('Dirección del proyecto');
    expect(url).toHaveValue('https://dev.azure.com/org/proyecto');
    expect(
      screen.getByText(
        'Por ejemplo, https://dev.azure.com/organizacion/proyecto',
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Solo lectura («Work Items: Read»). Se guarda en el llavero de macOS y nunca llega a los agentes.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Déjalo vacío para conservar el token actual.'),
    ).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Correo de Atlassian')).not.toBeInTheDocument();

    const token = screen.getByLabelText('Token de acceso personal');
    expect(token).toHaveAttribute('type', 'password');
    expect(token).toHaveAttribute('autocomplete', 'off');
    await user.type(token, '  secreto  ');
    expect(token).toHaveValue('  secreto  ');
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    await waitFor(() =>
      expect(connectMock).toHaveBeenCalledWith('p1', 'azuredevops', {
        url: 'https://dev.azure.com/org/proyecto',
        email: null,
        token: 'secreto',
      }),
    );
    expect(statusMock).toHaveBeenCalledWith('p1', 'azuredevops');
    expect(onStatusChange).toHaveBeenCalledWith(azureConnected);
    await waitFor(() =>
      expect(searchMock).toHaveBeenCalledWith(
        'p1',
        'azuredevops',
        '',
        false,
      ),
    );
    expect(await screen.findByText(/org\/proyecto/)).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
  });

  it('envía token nulo si se deja vacío y muestra el aviso de token guardado', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValue([]);
    connectMock.mockResolvedValueOnce(azureConnected);
    renderPanel();

    await user.click(
      await screen.findByRole('button', { name: 'Cambiar conexión' }),
    );
    expect(
      screen.getByText('Déjalo vacío para conservar el token actual.'),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Desconectar' }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    await waitFor(() =>
      expect(connectMock).toHaveBeenCalledWith('p1', 'azuredevops', {
        url: 'https://dev.azure.com/org/proyecto',
        email: null,
        token: null,
      }),
    );
  });

  it('muestra errores de validación por campo, enlaza los campos y enfoca el primero', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureDisconnected);
    connectMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: {
        url: 'Escribe la dirección del proyecto en Azure DevOps.',
        token: 'Escribe un token de acceso personal de lectura.',
      },
    });
    renderPanel();

    await screen.findByLabelText('Dirección del proyecto');
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los campos.',
    );
    expect(
      screen.getByText('Escribe la dirección del proyecto en Azure DevOps.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Escribe un token de acceso personal de lectura.'),
    ).toBeInTheDocument();
    const url = screen.getByLabelText('Dirección del proyecto');
    expect(url).toHaveAttribute('aria-invalid', 'true');
    expect(url).toHaveAttribute(
      'aria-describedby',
      'work-items-url-help work-items-url-error',
    );
    expect(url).toHaveFocus();
    const token = screen.getByLabelText('Token de acceso personal');
    expect(token).toHaveAttribute('aria-invalid', 'true');
    expect(token).toHaveAttribute(
      'aria-describedby',
      'work-items-token-help work-items-token-error',
    );

    connectMock.mockRejectedValueOnce({
      code: 'other',
      message:
        'Azure DevOps rechazó el token (caducado o no válido). Usa un token con permiso de lectura «Work Items (Read)».',
    });
    await user.type(token, 'pat-caducado');
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Azure DevOps rechazó el token (caducado o no válido).',
    );
    expect(screen.queryByText('pat-caducado')).not.toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Conectar' }),
    ).toBeInTheDocument();
    expect(searchMock).not.toHaveBeenCalled();
  });

  it('cancela la conexión cerrando el panel cuando no había conexión', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce({
      configured: null,
      hasToken: false,
      suggestedUrl: null,
    });
    const { onClose } = renderPanel();

    await screen.findByLabelText('Dirección del proyecto');
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('desconecta y vuelve al formulario con la dirección sugerida', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    const afterDisconnect = {
      configured: null,
      hasToken: false,
      suggestedUrl: 'https://dev.azure.com/org/proyecto',
    };
    disconnectMock.mockResolvedValueOnce(afterDisconnect);
    const { onStatusChange } = renderPanel();

    expect(await screen.findByText(/org\/proyecto/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Desconectar' }));

    await waitFor(() =>
      expect(disconnectMock).toHaveBeenCalledWith('p1', 'azuredevops'),
    );
    expect(onStatusChange).toHaveBeenCalledWith(afterDisconnect);
    expect(await screen.findByLabelText('Dirección del proyecto')).toHaveValue(
      'https://dev.azure.com/org/proyecto',
    );
    expect(
      screen.queryByText(/org\/proyecto/),
    ).not.toBeInTheDocument();
  });

  it('cambia conexión y cancelar vuelve a la lista sin cerrar', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    const { onClose } = renderPanel();

    await screen.findByText(/org\/proyecto/);
    await user.click(
      screen.getByRole('button', { name: 'Cambiar conexión' }),
    );
    expect(
      screen.getByLabelText('Dirección del proyecto'),
    ).toHaveValue('https://dev.azure.com/org/proyecto');
    expect(
      screen.getByText('Déjalo vacío para conservar el token actual.'),
    ).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Cancelar' }));

    expect(onClose).not.toHaveBeenCalled();
    expect(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
  });

  it('muestra el error si no se puede leer el estado', async () => {
    statusMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo leer la conexión.',
    });
    renderPanel();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo leer la conexión.',
    );
    statusMock.mockResolvedValueOnce(azureDisconnected);
    await userEvent
      .setup()
      .click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(
      await screen.findByLabelText('Dirección del proyecto'),
    ).toBeInTheDocument();
  });
});

describe('WorkItems: Jira', () => {
  it('conecta con correo y token, envía los argumentos exactos y muestra la clave', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(jiraDisconnected);
    connectMock.mockResolvedValueOnce(jiraConnected);
    searchMock.mockResolvedValueOnce([jiraSummary()]);
    const { onStatusChange } = renderPanel({ provider: 'jira' });

    const url = await screen.findByLabelText('Dirección del proyecto');
    expect(url).toHaveValue('https://equipo.atlassian.net/browse/PROJ');
    expect(
      screen.getByText(
        'Por ejemplo, https://equipo.atlassian.net/browse/PROJ',
      ),
    ).toBeInTheDocument();
    const email = screen.getByLabelText('Correo de Atlassian');
    expect(email).toHaveAttribute('type', 'email');
    expect(email).toHaveValue('');
    const token = screen.getByLabelText('Token de API');
    expect(token).toHaveAttribute('type', 'password');
    expect(token).toHaveAttribute('autocomplete', 'off');
    expect(
      screen.getByText(
        'Créalo en id.atlassian.com; si lleva permisos, basta con «read:jira-work». Se guarda en el llavero de macOS y nunca llega a los agentes.',
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText('Déjalo vacío para conservar el token actual.'),
    ).not.toBeInTheDocument();

    await user.type(email, '  ana@example.com  ');
    await user.type(token, '  token-jira  ');
    await user.click(screen.getByRole('button', { name: 'Conectar' }));

    await waitFor(() =>
      expect(connectMock).toHaveBeenCalledWith('p1', 'jira', {
        url: 'https://equipo.atlassian.net/browse/PROJ',
        email: 'ana@example.com',
        token: 'token-jira',
      }),
    );
    expect(statusMock).toHaveBeenCalledWith('p1', 'jira');
    expect(onStatusChange).toHaveBeenCalledWith(jiraConnected);
    await waitFor(() =>
      expect(searchMock).toHaveBeenCalledWith('p1', 'jira', '', false),
    );
    expect(await screen.findByText(/equipo\/PROJ/)).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: /PROJ-12.*El envío falla/ }),
    ).toBeInTheDocument();
    expect(
      screen.getByLabelText('Buscar tarea o bug'),
    ).toHaveAttribute(
      'placeholder',
      'Clave (PROJ-12), número, texto del título o enlace',
    );
  });

  it('solo ofrece conservar el token si el sitio y el correo no han cambiado', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(jiraConnected);
    searchMock.mockResolvedValue([]);
    connectMock.mockResolvedValueOnce(jiraConnected);
    renderPanel({ provider: 'jira' });

    await user.click(
      await screen.findByRole('button', { name: 'Cambiar conexión' }),
    );
    const url = screen.getByLabelText('Dirección del proyecto');
    const email = screen.getByLabelText('Correo de Atlassian');
    expect(url).toHaveValue('https://equipo.atlassian.net/browse/PROJ');
    expect(email).toHaveValue('ana@example.com');
    expect(
      screen.getByText('Déjalo vacío para conservar el token actual.'),
    ).toBeInTheDocument();

    await user.clear(url);
    await user.type(
      url,
      'https://equipo.atlassian.net/browse/OTRO',
    );
    expect(
      screen.queryByText('Déjalo vacío para conservar el token actual.'),
    ).not.toBeInTheDocument();

    await user.clear(url);
    await user.type(url, 'https://equipo.atlassian.net/browse/PROJ');
    expect(
      screen.getByText('Déjalo vacío para conservar el token actual.'),
    ).toBeInTheDocument();

    await user.clear(email);
    await user.type(email, 'otro@example.com');
    expect(
      screen.queryByText('Déjalo vacío para conservar el token actual.'),
    ).not.toBeInTheDocument();

    await user.clear(email);
    await user.type(email, 'ana@example.com');
    expect(
      screen.getByText('Déjalo vacío para conservar el token actual.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Conectar' }));
    await waitFor(() =>
      expect(connectMock).toHaveBeenCalledWith('p1', 'jira', {
        url: 'https://equipo.atlassian.net/browse/PROJ',
        email: 'ana@example.com',
        token: null,
      }),
    );
  });

  it('muestra los errores por campo de Jira y enfoca url, correo o token en ese orden', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce({
      configured: null,
      hasToken: false,
      suggestedUrl: null,
    });
    connectMock
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'Revisa los campos.',
        fields: {
          url: 'Escribe la dirección del proyecto en Jira.',
          email: 'Escribe el correo de tu cuenta de Atlassian.',
          token: 'Escribe un token de API de Atlassian.',
        },
      })
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'Revisa los campos.',
        fields: {
          email: 'Escribe un correo válido.',
          token: 'Escribe un token de API de Atlassian.',
        },
      })
      .mockRejectedValueOnce({
        code: 'invalid',
        message: 'Revisa los campos.',
        fields: {
          token: 'Escribe un token de API de Atlassian.',
        },
      });
    renderPanel({ provider: 'jira' });

    const url = await screen.findByLabelText('Dirección del proyecto');
    const email = screen.getByLabelText('Correo de Atlassian');
    const token = screen.getByLabelText('Token de API');
    const button = screen.getByRole('button', { name: 'Conectar' });

    await user.click(button);
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Revisa los campos.',
    );
    expect(
      screen.getByText('Escribe la dirección del proyecto en Jira.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Escribe el correo de tu cuenta de Atlassian.'),
    ).toBeInTheDocument();
    expect(
      screen.getByText('Escribe un token de API de Atlassian.'),
    ).toBeInTheDocument();
    expect(url).toHaveAttribute('aria-invalid', 'true');
    expect(url).toHaveAttribute(
      'aria-describedby',
      'work-items-url-help work-items-url-error',
    );
    expect(email).toHaveAttribute('aria-invalid', 'true');
    expect(email).toHaveAttribute(
      'aria-describedby',
      'work-items-email-error',
    );
    expect(token).toHaveAttribute('aria-invalid', 'true');
    expect(token).toHaveAttribute(
      'aria-describedby',
      'work-items-token-help work-items-token-error',
    );
    expect(url).toHaveFocus();

    await user.click(button);
    expect(await screen.findByText('Escribe un correo válido.')).toBeInTheDocument();
    expect(email).toHaveAttribute('aria-invalid', 'true');
    expect(url).not.toHaveAttribute('aria-invalid');
    expect(email).toHaveFocus();

    await user.click(button);
    await waitFor(() => expect(token).toHaveFocus());
    expect(email).not.toHaveAttribute('aria-invalid');
    expect(token).toHaveAttribute('aria-invalid', 'true');
  });

  it('muestra la clave de Jira en la lista y en la vista previa', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(jiraConnected);
    searchMock.mockResolvedValueOnce([jiraSummary()]);
    const jiraItem = imported({
      provider: 'jira',
      key: 'PROJ-12',
      webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
    });
    getItemMock.mockResolvedValueOnce(jiraItem);
    renderPanel({ provider: 'jira' });

    expect(
      await screen.findByRole('button', { name: /PROJ-12.*El envío falla/ }),
    ).toBeInTheDocument();
    expect(screen.queryByText('#42')).not.toBeInTheDocument();
    await user.click(
      screen.getByRole('button', { name: /PROJ-12.*El envío falla/ }),
    );
    expect(getItemMock).toHaveBeenCalledWith('p1', 'jira', 42);
    expect(
      await screen.findByText('PROJ-12 · Bug · Active'),
    ).toBeInTheDocument();
    expect(screen.getByText('Falla al pagar.')).toBeInTheDocument();
  });
});

describe('WorkItems: explorador y vista previa', () => {
  it('carga recientes al entrar, busca con el filtro de cerradas y avisa si no hay resultados', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([
      summary(),
      summary({
        id: 7,
        key: '#7',
        title: 'Añade envío gratis',
        itemType: 'Task',
        state: 'New',
        assignedTo: null,
        suggestedKind: 'change',
      }),
    ]);
    renderPanel();

    expect(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: /#7.*Añade envío gratis/ }),
    ).toBeInTheDocument();
    expect(searchMock).toHaveBeenNthCalledWith(
      1,
      'p1',
      'azuredevops',
      '',
      false,
    );

    const query = screen.getByLabelText('Buscar tarea o bug');
    expect(query).toHaveAttribute(
      'placeholder',
      'Número (#123), texto del título o enlace',
    );
    await user.type(query, '#77');
    await user.click(screen.getByRole('checkbox', { name: 'Incluir cerradas' }));
    searchMock.mockResolvedValueOnce([]);
    await user.click(screen.getByRole('button', { name: 'Buscar' }));

    await waitFor(() =>
      expect(searchMock).toHaveBeenNthCalledWith(
        2,
        'p1',
        'azuredevops',
        '#77',
        true,
      ),
    );
    expect(
      await screen.findByText('No se encontraron tareas.'),
    ).toBeInTheDocument();
  });

  it('muestra la vista previa de un Bug con enlaces, adjuntos y pasos con saltos', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockResolvedValueOnce(imported());
    renderPanel();

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    expect(getItemMock).toHaveBeenCalledWith('p1', 'azuredevops', 42);
    expect(
      await screen.findByText('#42 · Bug · Active'),
    ).toBeInTheDocument();
    expect(screen.getByText('Falla al pagar.')).toBeInTheDocument();
    expect(screen.getByText(/1\. Abre el carrito/)).toHaveTextContent(
      '2. Pulsa pagar',
    );
    expect(screen.getByText('Debe pagar.')).toBeInTheDocument();
    expect(screen.getByText('Foro:')).toBeInTheDocument();
    expect(
      screen.getByText('https://example.com/hilo'),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        'Incluye 2 adjuntos; en la petición se citan sus nombres sin descargarlos.',
      ),
    ).toBeInTheDocument();
    expect(screen.getByText('captura.png')).toBeInTheDocument();
    expect(screen.getByText('consola.txt')).toBeInTheDocument();
  });

  it('usa el singular cuando solo hay un adjunto', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockResolvedValueOnce(
      imported({ attachments: [{ name: 'captura.png', sizeBytes: null }] }),
    );
    renderPanel();

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    expect(
      await screen.findByText(
        'Incluye 1 adjunto; en la petición se cita su nombre sin descargarlo.',
      ),
    ).toBeInTheDocument();
  });

  it('ignora la respuesta obsoleta de una tarea si se elige otra antes', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([
      summary(),
      summary({ id: 50, key: '#50', title: 'Otra tarea', itemType: 'Task' }),
    ]);
    let resolveFirst!: (value: ImportedWorkItem) => void;
    const first = new Promise<ImportedWorkItem>((resolve) => {
      resolveFirst = resolve;
    });
    const second = imported({
      id: 50,
      key: '#50',
      title: 'Otra tarea',
      itemType: 'Task',
      suggestedKind: 'change',
    });
    getItemMock.mockReturnValueOnce(first);
    getItemMock.mockResolvedValueOnce(second);
    renderPanel();

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    await user.click(
      screen.getByRole('button', { name: /#50.*Otra tarea/ }),
    );
    expect(
      await screen.findByRole('heading', { name: 'Otra tarea' }),
    ).toBeInTheDocument();
    resolveFirst(imported());
    await waitFor(() =>
      expect(screen.queryByText('#42 · Bug · Active')).not.toBeInTheDocument(),
    );
    expect(screen.getByText('#50 · Task · Active')).toBeInTheDocument();
    expect(
      screen.getByRole('heading', { name: 'Otra tarea' }),
    ).toBeInTheDocument();
  });

  it('muestra el error al leer una tarea', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockRejectedValueOnce({
      code: 'notFound',
      message: 'No existe la tarea #42 en este proyecto.',
    });
    renderPanel();

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No existe la tarea #42 en este proyecto.',
    );
  });

  it('usa la tarea directamente si no hay borrador, y si coincide con el texto importado', async () => {
    const user = userEvent.setup();
    const result = imported();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockResolvedValueOnce(result);
    const onImport = vi.fn();
    const first = renderPanel({ onImport });

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );
    expect(onImport).toHaveBeenCalledWith(result);
    expect(
      screen.queryByText('Ya tienes texto escrito en la petición.'),
    ).not.toBeInTheDocument();
    first.unmount();

    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockResolvedValueOnce(result);
    const onImportSame = vi.fn();
    renderPanel({
      onImport: onImportSame,
      currentDraft: `  ${result.requestText}  `,
    });
    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );
    expect(onImportSame).toHaveBeenCalledWith(result);
  });

  it('pide confirmación antes de sustituir un borrador escrito', async () => {
    const user = userEvent.setup();
    const result = imported();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockResolvedValueOnce([summary()]);
    getItemMock.mockResolvedValueOnce(result);
    const onImport = vi.fn();
    renderPanel({ onImport, currentDraft: 'Mi borrador a medias' });

    await user.click(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    );
    await user.click(
      await screen.findByRole('button', { name: 'Usar como petición' }),
    );
    expect(onImport).not.toHaveBeenCalled();
    expect(
      screen.getByText('Ya tienes texto escrito en la petición.'),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(onImport).not.toHaveBeenCalled();
    expect(
      screen.queryByText('Ya tienes texto escrito en la petición.'),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Usar como petición' }));
    await user.click(
      screen.getByRole('button', { name: 'Sustituir petición' }),
    );
    expect(onImport).toHaveBeenCalledWith(result);
  });

  it('muestra el error de búsqueda y permite reintentar', async () => {
    const user = userEvent.setup();
    statusMock.mockResolvedValueOnce(azureConnected);
    searchMock.mockRejectedValueOnce({
      code: 'other',
      message: 'No se pudo consultar Azure DevOps.',
    });
    searchMock.mockResolvedValueOnce([summary()]);
    renderPanel();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'No se pudo consultar Azure DevOps.',
    );
    await user.click(screen.getByRole('button', { name: 'Actualizar' }));
    expect(
      await screen.findByRole('button', { name: /#42.*El envío falla/ }),
    ).toBeInTheDocument();
  });
});
