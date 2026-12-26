import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  activateSkill,
  addProject,
  agentTemplates,
  approvalView,
  checkDocuments,
  connectWorkItems,
  createProject,
  createPullRequest,
  createRepository,
  deactivateSkill,
  decideRun,
  deleteAgent,
  deleteOwnSkill,
  disconnectWorkItems,
  discardRun,
  dismissFindings,
  getRun,
  getWorkItem,
  importSkill,
  listProjects,
  listRuns,
  openPushed,
  pauseRun,
  pickFolder,
  projectBranches,
  projectSkills,
  projectUsage,
  pullRequestComments,
  pullRequestDraft,
  pushRun,
  pushTargets,
  readSkill,
  refreshPullRequest,
  removeProject,
  resumeRun,
  retryRun,
  reviseRun,
  runEvents,
  saveAgent,
  saveOwnSkill,
  searchWorkItems,
  startCorrection,
  startRun,
  decideScope,
  suggestCommands,
  toAppError,
  updateProject,
  type Decision,
  workItemsStatus,
} from './api';
import { defaultModels, makeProject } from '../test/fixtures';

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: invokeMock,
}));

beforeEach(() => {
  invokeMock.mockReset();
});

describe('comandos de la API', () => {
  it('lista proyectos sin argumentos', async () => {
    const projects = [makeProject()];
    invokeMock.mockResolvedValueOnce(projects);

    await expect(listProjects()).resolves.toEqual(projects);
    expect(invokeMock).toHaveBeenCalledWith('list_projects');
  });

  it('abre el selector de carpeta y admite cancelación', async () => {
    invokeMock.mockResolvedValueOnce(null);

    await expect(pickFolder()).resolves.toBeNull();
    expect(invokeMock).toHaveBeenCalledWith('pick_folder');
  });

  it('añade un proyecto con la ruta', async () => {
    const project = makeProject();
    invokeMock.mockResolvedValueOnce({ project, existing: false });

    await expect(addProject('/tmp/proyecto')).resolves.toEqual({
      project,
      existing: false,
    });
    expect(invokeMock).toHaveBeenCalledWith('add_project', {
      path: '/tmp/proyecto',
    });
  });

  it('crea un proyecto nuevo con su carpeta y nombre', async () => {
    const project = makeProject({ fresh: true });
    invokeMock.mockResolvedValueOnce(project);

    await expect(createProject('/tmp/proyectos', 'Tienda')).resolves.toEqual(
      project,
    );
    expect(invokeMock).toHaveBeenCalledWith('create_project', {
      parent: '/tmp/proyectos',
      name: 'Tienda',
    });
  });

  it('crea el repositorio de GitHub de una ejecución con su nombre', async () => {
    invokeMock.mockResolvedValueOnce(undefined);

    await expect(createRepository('r1', 'mi-proyecto')).resolves.toBeUndefined();
    expect(invokeMock).toHaveBeenCalledWith('create_repository', {
      id: 'r1',
      name: 'mi-proyecto',
    });
  });

  it('propaga el error estructurado de crear el proyecto o el repositorio', async () => {
    invokeMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'El nombre no es válido.',
    });
    await expect(createProject('/tmp', '-malo')).rejects.toEqual({
      code: 'invalid',
      message: 'El nombre no es válido.',
    });

    invokeMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Ya hay una subida en marcha.',
    });
    await expect(createRepository('r1', 'tienda')).rejects.toEqual({
      code: 'busy',
      message: 'Ya hay una subida en marcha.',
    });
  });

  it('pide las ramas con el identificador', async () => {
    invokeMock.mockResolvedValueOnce({ branches: ['main'], current: 'main' });

    await expect(projectBranches('p1')).resolves.toEqual({
      branches: ['main'],
      current: 'main',
    });
    expect(invokeMock).toHaveBeenCalledWith('project_branches', { id: 'p1' });
  });

  it('pide sugerencias de comandos con el identificador', async () => {
    const suggestion = {
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    };
    invokeMock.mockResolvedValueOnce(suggestion);

    await expect(suggestCommands('p1')).resolves.toEqual(suggestion);
    expect(invokeMock).toHaveBeenCalledWith('suggest_commands', { id: 'p1' });
  });

  it('completa el arreglo de los formateadores propuestos sin pisar el existente', async () => {
    invokeMock.mockResolvedValueOnce({
      setup: [],
      checks: [
        { name: 'formato', command: 'cargo fmt --all --check' },
        {
          name: 'estilo',
          command: 'black --check .',
          fix: 'black --quiet .',
        },
        { name: 'tests', command: 'npm test' },
      ],
    });

    await expect(suggestCommands('p1')).resolves.toEqual({
      setup: [],
      checks: [
        {
          name: 'formato',
          command: 'cargo fmt --all --check',
          fix: 'cargo fmt --all',
        },
        {
          name: 'estilo',
          command: 'black --check .',
          fix: 'black --quiet .',
        },
        { name: 'tests', command: 'npm test' },
      ],
    });
  });

  it('comprueba los documentos con carpetas y exclusiones', async () => {
    const report = {
      files: 2,
      unreadable: [{ path: 'a.pdf', reason: 'scanned' as const }],
      unmatchedExclusions: ['privado'],
    };
    invokeMock.mockResolvedValueOnce(report);

    await expect(
      checkDocuments(['/tmp/docs'], ['privado']),
    ).resolves.toEqual(report);
    expect(invokeMock).toHaveBeenCalledWith('check_documents', {
      documents: ['/tmp/docs'],
      exclusions: ['privado'],
    });
  });

  it('actualiza el proyecto completo', async () => {
    const project = makeProject();
    invokeMock.mockResolvedValueOnce(project);

    await expect(updateProject(project)).resolves.toEqual(project);
    expect(invokeMock).toHaveBeenCalledWith('update_project', { project });
  });

  it('quita un proyecto por identificador', async () => {
    invokeMock.mockResolvedValueOnce(undefined);

    await expect(removeProject('p1')).resolves.toBeUndefined();
    expect(invokeMock).toHaveBeenCalledWith('remove_project', { id: 'p1' });
  });

  it('lista las ejecuciones de todos los proyectos sin argumentos', async () => {
    invokeMock.mockResolvedValueOnce({ items: [], warnings: [] });

    await expect(listRuns()).resolves.toEqual({ items: [], warnings: [] });
    expect(invokeMock).toHaveBeenCalledWith('list_runs');
  });

  it('obtiene una ejecución con su estado', async () => {
    const details = {
      run: { id: 'r1' },
      working: true,
      workingSince: '2026-12-24T10:00:00Z',
      lastError: null,
    };
    invokeMock.mockResolvedValueOnce(details);

    await expect(getRun('r1')).resolves.toEqual(details);
    expect(invokeMock).toHaveBeenCalledWith('get_run', { id: 'r1' });
  });

  it('pide los sucesos desde una posición', async () => {
    invokeMock.mockResolvedValueOnce({ events: [], total: 0 });

    await expect(runEvents('r1', 7)).resolves.toEqual({ events: [], total: 0 });
    expect(invokeMock).toHaveBeenCalledWith('run_events', {
      id: 'r1',
      after: 7,
    });
  });

  it('pide la vista de aprobación', async () => {
    const view = {
      run: { id: 'r1' },
      tree: 'abc',
      documents: [],
      patch: null,
    };
    invokeMock.mockResolvedValueOnce(view);

    await expect(approvalView('r1')).resolves.toEqual(view);
    expect(invokeMock).toHaveBeenCalledWith('approval_view', { id: 'r1' });
  });

  it('inicia una ejecución con proyecto, petición y tipo', async () => {
    invokeMock.mockResolvedValueOnce('r1');
    invokeMock.mockResolvedValueOnce('r2');
    invokeMock.mockResolvedValueOnce('r3');

    await expect(startRun('p1', 'Añade envío gratis')).resolves.toBe('r1');
    await expect(startRun('p1', 'El envío falla', 'bug')).resolves.toBe('r2');
    await expect(
      startRun('p1', 'Crea una tienda', 'project', 'full'),
    ).resolves.toBe('r3');
    expect(invokeMock).toHaveBeenNthCalledWith(1, 'start_run', {
      projectId: 'p1',
      request: 'Añade envío gratis',
      kind: 'change',
      depth: 'quick',
      baseBranch: null,
      skills: null,
      agents: null,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'start_run', {
      projectId: 'p1',
      request: 'El envío falla',
      kind: 'bug',
      depth: 'quick',
      baseBranch: null,
      skills: null,
      agents: null,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'start_run', {
      projectId: 'p1',
      request: 'Crea una tienda',
      kind: 'project',
      depth: 'full',
      baseBranch: null,
      skills: null,
      agents: null,
    });
  });

  it('envía las skills y los agentes elegidos para la petición, incluso vacíos', async () => {
    invokeMock.mockResolvedValueOnce('r1');
    invokeMock.mockResolvedValueOnce('r2');
    invokeMock.mockResolvedValueOnce('r3');

    await startRun('p1', 'Cambio', 'change', 'quick', null, ['a', 'b'], ['g1']);
    await startRun('p1', 'Cambio', 'change', 'quick', null, [], []);
    await startRun('p1', 'Cambio', 'change', 'quick', null, ['a'], null);

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'start_run', {
      projectId: 'p1',
      request: 'Cambio',
      kind: 'change',
      depth: 'quick',
      baseBranch: null,
      skills: ['a', 'b'],
      agents: ['g1'],
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'start_run', {
      projectId: 'p1',
      request: 'Cambio',
      kind: 'change',
      depth: 'quick',
      baseBranch: null,
      skills: [],
      agents: [],
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'start_run', {
      projectId: 'p1',
      request: 'Cambio',
      kind: 'change',
      depth: 'quick',
      baseBranch: null,
      skills: ['a'],
      agents: null,
    });
  });

  it('pide, lee, activa y quita skills del proyecto', async () => {
    invokeMock.mockResolvedValue(undefined);

    await projectSkills('p1');
    await readSkill('p1', 'claude:diseno', 'available');
    await readSkill('p1', 'claude:diseno', 'active');
    await activateSkill('p1', 'claude:diseno', 'hash-1', ['drafter', 'reviewer'], true);
    await deactivateSkill('p1', 'claude:diseno');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'project_skills', {
      projectId: 'p1',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'read_skill', {
      projectId: 'p1',
      id: 'claude:diseno',
      version: 'available',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'read_skill', {
      projectId: 'p1',
      id: 'claude:diseno',
      version: 'active',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'activate_skill', {
      projectId: 'p1',
      id: 'claude:diseno',
      hash: 'hash-1',
      roles: ['drafter', 'reviewer'],
      includeDocuments: true,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(5, 'deactivate_skill', {
      projectId: 'p1',
      id: 'claude:diseno',
    });
  });

  it('guarda, importa y borra skills propias', async () => {
    invokeMock.mockResolvedValue('own:mia');

    await expect(
      saveOwnSkill(null, 'Mía', 'Descripción', 'Instrucciones'),
    ).resolves.toBe('own:mia');
    await expect(
      saveOwnSkill('own:mia', 'Otra', '', 'Más'),
    ).resolves.toBe('own:mia');
    await expect(importSkill('/tmp/skill')).resolves.toBe('own:mia');
    await deleteOwnSkill('own:mia');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'save_own_skill', {
      id: null,
      name: 'Mía',
      description: 'Descripción',
      instructions: 'Instrucciones',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'save_own_skill', {
      id: 'own:mia',
      name: 'Otra',
      description: '',
      instructions: 'Más',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'import_skill', {
      path: '/tmp/skill',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'delete_own_skill', {
      id: 'own:mia',
    });
  });

  it('envía la revisión completa, la rama elegida y la decisión del alcance', async () => {
    invokeMock.mockResolvedValue('r1');

    await startRun('p1', 'Cambio grande', 'change', 'full', 'dev');
    await decideScope('r1', {
      kind: 'requestChanges',
      revision: 2,
      comment: 'Más pequeño',
    });

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'start_run', {
      projectId: 'p1',
      request: 'Cambio grande',
      kind: 'change',
      depth: 'full',
      baseBranch: 'dev',
      skills: null,
      agents: null,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'decide_scope', {
      id: 'r1',
      decision: { kind: 'requestChanges', revision: 2, comment: 'Más pequeño' },
    });
  });

  it('corrige la propuesta con un comentario, también vacío', async () => {
    invokeMock.mockResolvedValue(undefined);

    await reviseRun('r1', 'El diagnóstico no es correcto');
    await reviseRun('r2', '');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'revise_run', {
      id: 'r1',
      comment: 'El diagnóstico no es correcto',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'revise_run', {
      id: 'r2',
      comment: '',
    });
  });

  it('descarta y recupera hallazgos con su etapa', async () => {
    invokeMock.mockResolvedValue(undefined);
    const findings = [
      { quote: 'El envío es gratis desde 50 €', problem: 'Usa 40 €' },
    ];

    await dismissFindings('r1', 'spec', findings, true);
    await dismissFindings('r1', 'diff', findings, false);

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'dismiss_findings', {
      id: 'r1',
      target: 'spec',
      findings,
      dismissed: true,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'dismiss_findings', {
      id: 'r1',
      target: 'diff',
      findings,
      dismissed: false,
    });
  });

  it('reanuda, pausa y descarta con el identificador', async () => {
    invokeMock.mockResolvedValue(undefined);

    await resumeRun('r1');
    await pauseRun('r1');
    await discardRun('r1');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'resume_run', { id: 'r1' });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'pause_run', { id: 'r1' });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'discard_run', { id: 'r1' });
  });

  it('envía la decisión de aprobación, revisión o cambios', async () => {
    invokeMock.mockResolvedValue(undefined);
    const approve: Decision = { kind: 'approve', tree: 'abc' };
    const review: Decision = { kind: 'review', tree: 'abc' };
    const requestChanges: Decision = {
      kind: 'requestChanges',
      tree: 'def',
      comment: 'Cambia el alcance',
      scope: 'spec',
    };
    const skipReview: Decision = {
      kind: 'requestChanges',
      tree: 'def',
      comment: 'No hace falta revisar',
      scope: 'spec',
      skipReview: true,
    };

    await decideRun('r1', approve);
    await decideRun('r2', review);
    await decideRun('r3', requestChanges);
    await decideRun('r4', skipReview);

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'decide_run', {
      id: 'r1',
      decision: approve,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'decide_run', {
      id: 'r2',
      decision: review,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'decide_run', {
      id: 'r3',
      decision: requestChanges,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'decide_run', {
      id: 'r4',
      decision: skipReview,
    });
  });

  it('pide los remotos, sube la rama y abre los enlaces con el identificador', async () => {
    invokeMock.mockResolvedValue(undefined);
    const remotes = [
      { name: 'origin', url: 'https://github.com/o/r.git' },
      { name: 'upstream', url: 'git@github.com:o/r.git' },
    ];
    invokeMock.mockResolvedValueOnce(remotes);

    await expect(pushTargets('r1')).resolves.toEqual(remotes);
    await pushRun('r1', 'origin');
    await pushRun('r1', 'origin', true);
    await openPushed('r1', 'branch');
    await openPushed('r1', 'pullRequest');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'push_targets', { id: 'r1' });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'push_run', {
      id: 'r1',
      remote: 'origin',
      separate: false,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'push_run', {
      id: 'r1',
      remote: 'origin',
      separate: true,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'open_pushed', {
      id: 'r1',
      target: 'branch',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(5, 'open_pushed', {
      id: 'r1',
      target: 'pullRequest',
    });
  });

  it('propaga el error estructurado de subir la rama', async () => {
    invokeMock.mockRejectedValueOnce({
      code: 'busy',
      message: 'Ya se está subiendo la rama.',
    });

    await expect(pushRun('r1', 'origin')).rejects.toEqual({
      code: 'busy',
      message: 'Ya se está subiendo la rama.',
    });
  });

  it('pide el borrador, crea y actualiza la pull request con los argumentos exactos', async () => {
    const draft = {
      title: 'Añadir envío gratis',
      body: '## Por qué\n\nTexto.',
      repo: 'equipo/proyecto',
      base: 'main',
      head: 'harness/r1',
      problem: null,
    };
    invokeMock.mockResolvedValueOnce(draft);
    invokeMock.mockResolvedValueOnce(undefined);
    invokeMock.mockResolvedValueOnce(undefined);

    await expect(pullRequestDraft('r1')).resolves.toEqual(draft);
    await expect(
      createPullRequest('r1', 'Añadir envío gratis', '## Por qué\n\nTexto.', true),
    ).resolves.toBeUndefined();
    await expect(refreshPullRequest('r1')).resolves.toBeUndefined();

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'pull_request_draft', {
      id: 'r1',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'create_pull_request', {
      id: 'r1',
      title: 'Añadir envío gratis',
      body: '## Por qué\n\nTexto.',
      draft: true,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'refresh_pull_request', {
      id: 'r1',
    });
  });

  it('pide los comentarios de la pull request y empieza una corrección con el texto exacto', async () => {
    const result = {
      number: 7,
      repo: 'equipo/proyecto',
      upToDate: true,
      truncated: false,
      open: true,
      comments: [
        {
          id: 'c1',
          kind: 'thread' as const,
          author: 'ana',
          body: 'Cambia esto',
          path: 'src/a.rs',
          line: 10,
          outdated: false,
          url: 'https://github.com/equipo/proyecto/pull/7#discussion_r1',
          at: '2026-12-24T10:00:00Z',
          replies: [{ author: 'luis', body: 'Respuesta' }],
        },
      ],
      failedChecks: [
        {
          id: 'check:CI/verify',
          name: 'verify',
          workflow: 'CI',
          summary: null,
          log: 'fallo',
          logError: false,
          url: 'https://github.com/equipo/proyecto/actions/runs/1',
        },
      ],
      checksPending: false,
    };
    invokeMock.mockResolvedValueOnce(result);
    invokeMock.mockResolvedValueOnce('r9');

    await expect(pullRequestComments('r1')).resolves.toEqual(result);
    await expect(
      startCorrection('r1', 'Corrige lo que piden estos comentarios.'),
    ).resolves.toBe('r9');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'pull_request_comments', {
      id: 'r1',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'start_correction', {
      id: 'r1',
      request: 'Corrige lo que piden estos comentarios.',
    });
  });

  it('propaga el error de crear o actualizar la pull request como el de subir', async () => {
    invokeMock.mockRejectedValueOnce({
      code: 'other',
      message: 'Falta iniciar sesión en GitHub.\ngh auth login',
    });

    await expect(
      createPullRequest('r1', 'Título', '', false),
    ).rejects.toEqual({
      code: 'other',
      message: 'Falta iniciar sesión en GitHub.\ngh auth login',
    });
  });

  it('reintenta con modelos y agentes, o con null para cada uno', async () => {
    invokeMock.mockResolvedValue(undefined);
    const models = defaultModels();
    const agents = [
      { id: 'g1', choice: { cli: 'claude' as const, model: 'claude-sonnet-5-6' } },
      { id: 'g2', choice: null },
    ];

    await retryRun('r1', models, agents);
    await retryRun('r2', null, null);
    await retryRun('r3', models);

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'retry_run', {
      id: 'r1',
      models,
      agents,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'retry_run', {
      id: 'r2',
      models: null,
      agents: null,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'retry_run', {
      id: 'r3',
      models,
      agents: null,
    });
  });

  it('pide plantillas, guarda y borra agentes del proyecto', async () => {
    invokeMock.mockResolvedValue([]);
    const agent = {
      id: null,
      name: 'Seguridad',
      instructions: 'Revisa inyecciones.',
      kind: 'reviewer' as const,
      paths: [],
      stages: ['diff' as const],
      choice: null,
      skills: ['own:guia'],
    };

    await agentTemplates('p1');
    await saveAgent('p1', agent);
    await deleteAgent('p1', 'g1');

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'agent_templates', {
      projectId: 'p1',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'save_agent', {
      projectId: 'p1',
      agent,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'delete_agent', {
      projectId: 'p1',
      id: 'g1',
    });
  });

  it('pide el estado, conecta, desconecta y consulta tareas con proveedor', async () => {
    const azureStatus = {
      configured: {
        label: 'org/proyecto',
        webUrl: 'https://dev.azure.com/org/proyecto',
        email: null,
      },
      hasToken: true,
      suggestedUrl: null,
    };
    const jiraStatus = {
      configured: {
        label: 'equipo/PROJ',
        webUrl: 'https://equipo.atlassian.net/browse/PROJ',
        email: 'ana@example.com',
      },
      hasToken: true,
      suggestedUrl: null,
    };
    const disconnected = {
      configured: null,
      hasToken: false,
      suggestedUrl: 'https://equipo.atlassian.net/browse/PROJ',
    };
    const results = [
      {
        id: 42,
        key: 'PROJ-12',
        title: 'El envío falla',
        itemType: 'Bug',
        state: 'Active',
        assignedTo: 'Ana',
        suggestedKind: 'bug' as const,
        webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
      },
    ];
    const imported = {
      item: {
        provider: 'jira' as const,
        id: 42,
        key: 'PROJ-12',
        title: 'El envío falla',
        itemType: 'Bug',
        state: 'Active',
        assignedTo: 'Ana',
        suggestedKind: 'bug' as const,
        description: 'Falla al pagar',
        reproSteps: '1. Pulsa pagar',
        acceptanceCriteria: 'Debe pagar',
        tags: ['envío'],
        webUrl: 'https://equipo.atlassian.net/browse/PROJ-12',
        links: [{ label: 'Foro', url: 'https://example.com/hilo' }],
        attachments: [{ name: 'captura.png', sizeBytes: 1024 }],
      },
      requestText: 'PROJ-12 (Bug): El envío falla',
    };
    invokeMock.mockResolvedValueOnce(azureStatus);
    invokeMock.mockResolvedValueOnce(azureStatus);
    invokeMock.mockResolvedValueOnce(jiraStatus);
    invokeMock.mockResolvedValueOnce(jiraStatus);
    invokeMock.mockResolvedValueOnce(disconnected);
    invokeMock.mockResolvedValueOnce(results);
    invokeMock.mockResolvedValueOnce(imported);

    await expect(workItemsStatus('p1', 'azuredevops')).resolves.toEqual(
      azureStatus,
    );
    await expect(
      connectWorkItems('p1', 'azuredevops', {
        url: 'https://dev.azure.com/org/proyecto',
        email: null,
        token: 'pat',
      }),
    ).resolves.toEqual(azureStatus);
    await expect(
      connectWorkItems('p1', 'jira', {
        url: 'https://equipo.atlassian.net/browse/PROJ',
        email: 'ana@example.com',
        token: null,
      }),
    ).resolves.toEqual(jiraStatus);
    await expect(workItemsStatus('p1', 'jira')).resolves.toEqual(jiraStatus);
    await expect(disconnectWorkItems('p1', 'jira')).resolves.toEqual(
      disconnected,
    );
    await expect(searchWorkItems('p1', 'jira', 'PROJ-12', true)).resolves.toEqual(
      results,
    );
    await expect(getWorkItem('p1', 'jira', 42)).resolves.toEqual(imported);

    expect(invokeMock).toHaveBeenNthCalledWith(1, 'work_items_status', {
      projectId: 'p1',
      provider: 'azuredevops',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(2, 'connect_work_items', {
      projectId: 'p1',
      provider: 'azuredevops',
      input: {
        url: 'https://dev.azure.com/org/proyecto',
        email: null,
        token: 'pat',
      },
    });
    expect(invokeMock).toHaveBeenNthCalledWith(3, 'connect_work_items', {
      projectId: 'p1',
      provider: 'jira',
      input: {
        url: 'https://equipo.atlassian.net/browse/PROJ',
        email: 'ana@example.com',
        token: null,
      },
    });
    expect(invokeMock).toHaveBeenNthCalledWith(4, 'work_items_status', {
      projectId: 'p1',
      provider: 'jira',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(5, 'disconnect_work_items', {
      projectId: 'p1',
      provider: 'jira',
    });
    expect(invokeMock).toHaveBeenNthCalledWith(6, 'search_work_items', {
      projectId: 'p1',
      provider: 'jira',
      query: 'PROJ-12',
      includeClosed: true,
    });
    expect(invokeMock).toHaveBeenNthCalledWith(7, 'get_work_item', {
      projectId: 'p1',
      provider: 'jira',
      workItemId: 42,
    });
  });

  it('conecta con campos nulos y propaga los errores por campo', async () => {
    const status = {
      configured: null,
      hasToken: false,
      suggestedUrl: null,
    };
    invokeMock.mockResolvedValueOnce(status);
    await expect(
      connectWorkItems('p1', 'jira', { url: '', email: null, token: null }),
    ).resolves.toEqual(status);
    expect(invokeMock).toHaveBeenLastCalledWith('connect_work_items', {
      projectId: 'p1',
      provider: 'jira',
      input: { url: '', email: null, token: null },
    });

    invokeMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: {
        url: 'Escribe la dirección del proyecto en Jira.',
        email: 'Escribe el correo de tu cuenta de Atlassian.',
        token: 'Escribe un token de API de Atlassian.',
      },
    });
    await expect(
      connectWorkItems('p1', 'jira', {
        url: 'https://equipo.atlassian.net/browse/PROJ',
        email: '',
        token: null,
      }),
    ).rejects.toEqual({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: {
        url: 'Escribe la dirección del proyecto en Jira.',
        email: 'Escribe el correo de tu cuenta de Atlassian.',
        token: 'Escribe un token de API de Atlassian.',
      },
    });
  });

  it('convierte un rechazo estructurado del backend en AppError', async () => {
    invokeMock.mockRejectedValueOnce({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: { name: 'Falta el nombre.' },
    });

    await expect(updateProject(makeProject())).rejects.toEqual({
      code: 'invalid',
      message: 'Revisa los campos.',
      fields: { name: 'Falta el nombre.' },
    });
  });

  it('convierte cualquier otro rechazo en un AppError visible', async () => {
    invokeMock.mockRejectedValueOnce(new Error('fallo inesperado'));

    await expect(listProjects()).rejects.toEqual({
      code: 'other',
      message: 'fallo inesperado',
    });
  });
});

describe('toAppError', () => {
  it('conserva código, mensaje y campos válidos', () => {
    expect(
      toAppError({
        code: 'busy',
        message: 'Hay una ejecución en marcha.',
        fields: { name: 'Mal', otro: 3 },
      }),
    ).toEqual({
      code: 'busy',
      message: 'Hay una ejecución en marcha.',
      fields: { name: 'Mal' },
    });
  });

  it('normaliza códigos desconocidos y mensajes ausentes', () => {
    expect(toAppError({ code: 'raro', message: '' })).toEqual({
      code: 'other',
      message: 'Ha ocurrido un error inesperado.',
    });
    expect(toAppError({})).toEqual({
      code: 'other',
      message: 'Ha ocurrido un error inesperado.',
    });
  });

  it('acepta cadenas, Error y valores sin mensaje', () => {
    expect(toAppError('texto del backend')).toEqual({
      code: 'other',
      message: 'texto del backend',
    });
    expect(toAppError(new Error('mensaje'))).toEqual({
      code: 'other',
      message: 'mensaje',
    });
    expect(toAppError(42)).toEqual({
      code: 'other',
      message: 'Ha ocurrido un error inesperado.',
    });
  });
});

describe('uso', () => {
  it('pide el uso de un proyecto por su id', async () => {
    invokeMock.mockResolvedValueOnce(null);

    await projectUsage('p1');

    expect(invokeMock).toHaveBeenCalledWith('project_usage', { id: 'p1' });
  });
});
