import type { WorkItemProvider } from './api';

export type WorkItemsTexts = {
  panelLabel: string;
  loading: string;
  hint: string;
  urlLabel: string;
  urlHelp: string;
  emailLabel: string;
  tokenLabel: string;
  tokenHelp: string;
  searchLabel: string;
  searchPlaceholder: string;
  resultsLabel: string;
  showEmail: boolean;
};

export const WORK_ITEMS_TEXTS: Record<WorkItemProvider, WorkItemsTexts> = {
  azuredevops: {
    panelLabel: 'Azure DevOps',
    loading: 'Leyendo la conexión de Azure DevOps…',
    hint: 'Conecta este proyecto a Azure DevOps en modo de solo lectura.',
    urlLabel: 'Dirección del proyecto',
    urlHelp: 'Por ejemplo, https://dev.azure.com/organizacion/proyecto',
    emailLabel: '',
    tokenLabel: 'Token de acceso personal',
    tokenHelp:
      'Solo lectura («Work Items: Read»). Se guarda en el llavero de macOS y nunca llega a los agentes.',
    searchLabel: 'Buscar tarea o bug',
    searchPlaceholder: 'Número (#123), texto del título o enlace',
    resultsLabel: 'Tareas de Azure DevOps',
    showEmail: false,
  },
  jira: {
    panelLabel: 'Jira',
    loading: 'Leyendo la conexión de Jira…',
    hint: 'Conecta este proyecto a Jira en modo de solo lectura.',
    urlLabel: 'Dirección del proyecto',
    urlHelp: 'Por ejemplo, https://equipo.atlassian.net/browse/PROJ',
    emailLabel: 'Correo de Atlassian',
    tokenLabel: 'Token de API',
    tokenHelp:
      'Créalo en id.atlassian.com; si lleva permisos, basta con «read:jira-work». Se guarda en el llavero de macOS y nunca llega a los agentes.',
    searchLabel: 'Buscar tarea o bug',
    searchPlaceholder: 'Clave (PROJ-12), número, texto del título o enlace',
    resultsLabel: 'Tareas de Jira',
    showEmail: true,
  },
};
