<script module lang="ts">
  let nextDeliveredDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type {
    PullComments,
    PullRequestDraft,
    PushedLinkTarget,
    Remote,
    Run,
  } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import PullRequestComments from './PullRequestComments.svelte';
  import PullRequestForm from './PullRequestForm.svelte';
  import {
    canCreatePullRequest,
    isGitHubPushed,
    pullRequestSummary,
  } from './pullRequest';
  import { correctionRequest } from './pullRequestComments';

  type Props = {
    run: Run;
    targets?: Remote[];
    targetsLoaded?: boolean;
    pushing?: boolean;
    error?: string | null;
    pullRequestError?: string | null;
    correctionError?: string | null;
    refreshingPullRequest?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    copyActions?: Snippet;
    onPush: (
      remote: string,
      separate?: boolean,
    ) => Promise<boolean> | boolean | void;
    onCreateRepository?: (id: string, name: string) => Promise<boolean>;
    onOpen: (target: PushedLinkTarget) => Promise<void> | void;
    onPullRequestDraft?: (id: string) => Promise<PullRequestDraft | null>;
    onCreatePullRequest?: (
      id: string,
      title: string,
      body: string,
      draft: boolean,
    ) => Promise<boolean>;
    onRefreshPullRequest?: (id: string) => Promise<boolean | void>;
    onPullRequestComments?: (id: string) => Promise<PullComments | null>;
    onStartCorrection?: (id: string, request: string) => Promise<string | null>;
  };

  type ErrorInfo = { first: string; detail: string };

  function parseError(text: string | null): ErrorInfo | null {
    if (text === null || text.trim() === '') return null;
    const lines = text.split(/\r?\n/);
    const first = (lines[0] ?? '').trim();
    const detail = lines.slice(1).join('\n').trim();
    if (first === '') return { first: text.trim(), detail: '' };
    return { first, detail };
  }

  let {
    run,
    targets = [],
    targetsLoaded = true,
    pushing = false,
    error = null,
    pullRequestError = null,
    correctionError = null,
    refreshingPullRequest = false,
    notices,
    noticeCount = 0,
    copyActions,
    onPush,
    onCreateRepository,
    onOpen,
    onPullRequestDraft,
    onCreatePullRequest,
    onRefreshPullRequest,
    onPullRequestComments,
    onStartCorrection,
  }: Props = $props();

  const uid = `delivered-remote-${++nextDeliveredDecisionId}`;

  function defaultRemote(list: Remote[]): string {
    return list.find((remote) => remote.name === 'origin')?.name ??
      list[0]?.name ??
      '';
  }

  function defaultRepositoryName(repo: string): string {
    const clean = repo.replace(/[\\/]+$/, '');
    const folder = clean.split(/[\\/]/).pop() ?? '';
    const replaced = folder.replace(/[^A-Za-z0-9._-]/g, '-');
    const trimmed = replaced.replace(/^[.-]+/, '');
    return (trimmed === '' ? 'proyecto' : trimmed).slice(0, 100);
  }

  function targetsKey(list: Remote[]): string {
    return list.map((remote) => `${remote.name}\u0000${remote.url}`).join('\u0001');
  }

  let selectedRemote = $state(
    untrack(() => defaultRemote(targets)),
  );
  let sending = $state(false);
  let opening = $state(false);
  let destroyed = false;
  let currentRunId = untrack(() => run.id);
  let currentTargetsKey = untrack(() => targetsKey(targets));

  let draft = $state<PullRequestDraft | null>(null);
  let formOpen = $state(false);
  let title = $state('');
  let body = $state('');
  let draftOption = $state(false);
  let loadingDraft = $state(false);
  let sendingPullRequest = $state(false);
  let refreshingLocally = $state(false);
  let correctionOpen = $state(false);
  let commentsLoading = $state(false);
  let commentsResult = $state<PullComments | null>(null);
  let selectedComments = $state<string[]>([]);
  let correctionNote = $state('');
  let startingCorrection = $state(false);
  let repoFormOpen = $state(false);
  let repoName = $state('');
  let creatingRepo = $state(false);
  let correctionRequestId = 0;
  let stateEpoch = 0;

  onDestroy(() => {
    destroyed = true;
    stateEpoch += 1;
    correctionRequestId += 1;
  });

  function resetPullRequestState() {
    stateEpoch += 1;
    draft = null;
    formOpen = false;
    title = '';
    body = '';
    draftOption = false;
    loadingDraft = false;
    sendingPullRequest = false;
    refreshingLocally = false;
    correctionRequestId += 1;
    correctionOpen = false;
    commentsLoading = false;
    commentsResult = null;
    selectedComments = [];
    correctionNote = '';
    startingCorrection = false;
    repoFormOpen = false;
    repoName = '';
    creatingRepo = false;
  }

  $effect(() => {
    const id = run.id;
    const key = targetsKey(targets);
    untrack(() => {
      if (id !== currentRunId) {
        currentRunId = id;
        currentTargetsKey = key;
        selectedRemote = defaultRemote(targets);
        sending = false;
        opening = false;
        resetPullRequestState();
        return;
      }
      if (key !== currentTargetsKey) {
        currentTargetsKey = key;
        if (!targets.some((remote) => remote.name === selectedRemote)) {
          selectedRemote = defaultRemote(targets);
        }
      }
    });
  });

  const pushed = $derived(run.pushed ?? null);
  const isProject = $derived(run.kind === 'project');
  const github = $derived(isGitHubPushed(pushed));
  const savedPullRequest = $derived(
    github ? run.pullRequest ?? null : null,
  );
  const correctionInfo = $derived(run.corrects ?? null);
  const repositoryMode = $derived(
    isProject &&
      pushed === null &&
      correctionInfo === null &&
      targetsLoaded &&
      targets.length === 0,
  );
  const repositoryNote = $derived(
    `Será privado. Se subirán ${run.project.baseBranch} y harness/${run.id}.`,
  );
  const projectEmptyRemoteNote = $derived(
    isProject && (run.project.baseBranch ?? '').trim() !== ''
      ? ` Si el remoto está vacío, se subirá también ${run.project.baseBranch.trim()}.`
      : '',
  );
  const notInstalled = $derived(draft?.problem === 'notInstalled');
  const prFormOpen = $derived(
    github && savedPullRequest === null && !notInstalled && formOpen,
  );
  const errorInfo = $derived(parseError(error));
  const prErrorInfo = $derived(parseError(pullRequestError));
  const correctionErrorInfo = $derived(parseError(correctionError));
  const failedChecks = $derived(savedPullRequest?.checks.failed ?? []);
  // Con el formulario de corrección abierto ya salen en su lista.
  const hasFailedChecks = $derived(
    failedChecks.length > 0 && !correctionOpen,
  );
  const currentRemote = $derived(
    targets.find((remote) => remote.name === selectedRemote) ?? null,
  );
  const canCorrectComments = $derived(
    github && savedPullRequest?.state === 'open',
  );
  const correctionHasDestination = $derived(
    correctionInfo !== null && correctionInfo.remote !== '',
  );
  const correctionStartHidden = $derived(
    correctionOpen &&
      commentsResult !== null &&
      (!commentsResult.open ||
        !commentsResult.upToDate ||
        (commentsResult.comments.length === 0 &&
          (commentsResult.failedChecks ?? []).length === 0)),
  );
  const correctionCanStart = $derived(
    correctionOpen &&
      commentsResult !== null &&
      commentsResult.open &&
      commentsResult.upToDate &&
      selectedComments.length > 0,
  );
  const correctionText = $derived.by(() => {
    if (commentsResult === null) return '';
    const checks = (commentsResult.failedChecks ?? []).filter((check) =>
      selectedComments.includes(check.id),
    );
    const chosen = commentsResult.comments.filter((comment) =>
      selectedComments.includes(comment.id),
    );
    return correctionRequest(
      commentsResult.number,
      checks,
      chosen,
      correctionNote,
    );
  });
  $effect(() => {
    if (pushed !== null || (targetsLoaded && targets.length > 0)) {
      if (repoFormOpen) repoFormOpen = false;
      if (creatingRepo) creatingRepo = false;
    }
  });
  const stateName = $derived.by(
    ():
      | 'question'
      | 'pushing'
      | 'failed'
      | 'pushed'
      | 'delivered'
      | 'repository'
      | 'correcting'
      | 'correctingPush'
      | 'correctingFailed' => {
      if (!pushed && correctionInfo) {
        if (pushing || sending) return 'correctingPush';
        if (errorInfo) return 'correctingFailed';
        return 'correcting';
      }
      if (pushed) return 'pushed';
      if (repositoryMode) return 'repository';
      if (pushing || sending) return 'pushing';
      if (errorInfo) return 'failed';
      if (targets.length > 0) return 'question';
      return 'delivered';
    },
  );
  const canPush = $derived(
    targets.some((remote) => remote.name === selectedRemote),
  );
  const barTitle = $derived.by(() => {
    switch (stateName) {
      case 'correcting':
      case 'correctingFailed':
        return `¿Subo la corrección a la pull request #${correctionInfo?.number ?? ''}?`;
      case 'correctingPush':
        return 'Subiendo la rama…';
      case 'question':
      case 'failed':
        return '¿Subo también la rama?';
      case 'pushing':
        return 'Subiendo la rama…';
      case 'repository':
        return repoFormOpen ? 'Crear repositorio en GitHub' : 'Entregada';
      case 'pushed':
        if (savedPullRequest) {
          return correctionOpen
            ? `Corregir la pull request #${savedPullRequest.number}`
            : `Pull request #${savedPullRequest.number}`;
        }
        if (prFormOpen) return 'Crear pull request';
        return 'Rama subida';
      default:
        return 'Entregada';
    }
  });
  const barNote = $derived.by((): string | undefined => {
    switch (stateName) {
      case 'correcting':
      case 'correctingFailed':
      case 'correctingPush':
        return `Irá a la rama ${correctionInfo?.branch ?? ''} en ${correctionInfo?.remote ?? ''}. No se hace merge ni se responde a los comentarios.`;
      case 'pushed':
        if (correctionOpen) {
          return correctionStartHidden
            ? undefined
            : 'Se enviarán a los modelos del proyecto.';
        }
        if (savedPullRequest) return pullRequestSummary(savedPullRequest);
        if (prFormOpen) return undefined;
        return `harness/${run.id} en ${pushed?.remote ?? ''}`;
      case 'pushing':
        return currentRemote?.name ?? selectedRemote;
      case 'question':
      case 'failed': {
        const name = currentRemote?.name ?? selectedRemote;
        const url = currentRemote?.url ?? '';
        return (
          (url
            ? `harness/${run.id} irá a ${name} (${url}). No se hace merge.`
            : `harness/${run.id} irá a ${name}. No se hace merge.`) +
          projectEmptyRemoteNote
        );
      }
      default:
        return `harness/${run.id}`;
    }
  });
  const ownsNotices = $derived(
    errorInfo !== null ||
      prErrorInfo !== null ||
      correctionErrorInfo !== null ||
      (savedPullRequest !== null && hasFailedChecks),
  );
  const hasNotices = $derived(
    ownsNotices || noticeCount > 0 || notices !== undefined,
  );
  const totalNoticeCount = $derived(
    noticeCount +
      (errorInfo ? 1 : 0) +
      (prErrorInfo ? 1 : 0) +
      (correctionErrorInfo ? 1 : 0) +
      (savedPullRequest !== null && hasFailedChecks ? 1 : 0),
  );

  async function submitPush(separate = false) {
    if (
      stateName === 'pushing' ||
      stateName === 'correctingPush' ||
      startingCorrection ||
      sending
    ) {
      return;
    }
    const useCorrection = correctionInfo !== null;
    const sentRemote = useCorrection
      ? correctionInfo.remote
      : selectedRemote;
    if (useCorrection) {
      if (!correctionHasDestination) return;
    } else if (!canPush || separate) {
      return;
    }
    const sentRunId = run.id;
    sending = true;
    try {
      if (separate) await onPush(sentRemote, true);
      else await onPush(sentRemote);
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed && run.id === sentRunId) sending = false;
    }
  }

  async function openLink(target: PushedLinkTarget) {
    if (opening) return;
    const sentRunId = run.id;
    opening = true;
    try {
      await onOpen(target);
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed && run.id === sentRunId) opening = false;
    }
  }

  async function focusTitle(sentRunId: string, epoch: number) {
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    document.getElementById(`${uid}-pr-title`)?.focus();
  }

  async function openForm() {
    if (loadingDraft || sending) return;
    if (draft && draft.problem !== 'notInstalled') {
      formOpen = true;
      await focusTitle(run.id, stateEpoch);
      return;
    }
    const sentRunId = run.id;
    const epoch = stateEpoch;
    loadingDraft = true;
    try {
      const result = onPullRequestDraft
        ? await onPullRequestDraft(sentRunId)
        : null;
      if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
      if (!result) return;
      draft = result;
      if (result.problem === 'notInstalled') {
        formOpen = false;
        return;
      }
      title = result.title;
      body = result.body;
      draftOption = false;
      formOpen = true;
      await focusTitle(sentRunId, epoch);
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed && stateEpoch === epoch && run.id === sentRunId) {
        loadingDraft = false;
      }
    }
  }

  async function cancelForm() {
    if (sendingPullRequest) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    formOpen = false;
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    document.getElementById(`${uid}-request`)?.focus();
  }

  async function submitPullRequest() {
    if (
      sendingPullRequest ||
      !draft ||
      !canCreatePullRequest(title, body)
    ) {
      return;
    }
    const sentRunId = run.id;
    const epoch = stateEpoch;
    const sentTitle = title;
    const sentBody = body;
    const sentDraft = draftOption;
    sendingPullRequest = true;
    let ok = false;
    try {
      ok = onCreatePullRequest
        ? (await onCreatePullRequest(
            sentRunId,
            sentTitle,
            sentBody,
            sentDraft,
          )) !== false
        : false;
    } catch {
      ok = false;
    } finally {
      if (
        !destroyed &&
        stateEpoch === epoch &&
        run.id === sentRunId
      ) {
        sendingPullRequest = false;
      }
    }
    if (!ok) return;
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    formOpen = false;
    draft = null;
    title = '';
    body = '';
    draftOption = false;
  }

  async function refreshPullRequest() {
    if (refreshingLocally || refreshingPullRequest) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    refreshingLocally = true;
    try {
      await onRefreshPullRequest?.(sentRunId);
    } catch {
      // El padre muestra el error de la acción.
    } finally {
      if (!destroyed && stateEpoch === epoch && run.id === sentRunId) {
        refreshingLocally = false;
      }
    }
  }

  async function focusCorrection(sentRunId: string, epoch: number) {
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    const panel = document.getElementById(`${uid}-comments-panel`);
    const first = panel?.querySelector<HTMLInputElement>(
      'input[type="checkbox"]',
    );
    (first ?? panel)?.focus();
  }

  async function openCorrection() {
    if (commentsLoading || startingCorrection) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    const requestId = ++correctionRequestId;
    correctionOpen = true;
    commentsLoading = true;
    // Se vuelve a leer cada vez; lo elegido y la nota se conservan.
    commentsResult = null;
    await focusCorrection(sentRunId, epoch);
    let result: PullComments | null = null;
    try {
      result = onPullRequestComments
        ? await onPullRequestComments(sentRunId)
        : null;
    } catch {
      result = null;
    } finally {
      if (
        !destroyed &&
        stateEpoch === epoch &&
        run.id === sentRunId &&
        requestId === correctionRequestId
      ) {
        commentsLoading = false;
      }
    }
    if (
      destroyed ||
      stateEpoch !== epoch ||
      run.id !== sentRunId ||
      requestId !== correctionRequestId
    ) {
      return;
    }
    if (result === null) {
      correctionOpen = false;
      return;
    }
    commentsResult = result;
    const available = new Set([
      ...result.comments.map((comment) => comment.id),
      ...(result.failedChecks ?? []).map((check) => check.id),
    ]);
    selectedComments = selectedComments.filter((id) => available.has(id));
    await focusCorrection(sentRunId, epoch);
  }

  async function cancelCorrection() {
    if (startingCorrection) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    correctionRequestId += 1;
    correctionOpen = false;
    commentsLoading = false;
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    document.getElementById(`${uid}-correct`)?.focus();
  }

  function toggleComment(commentId: string, checked: boolean) {
    if (checked) {
      if (!selectedComments.includes(commentId)) {
        selectedComments = [...selectedComments, commentId];
      }
    } else {
      selectedComments = selectedComments.filter((id) => id !== commentId);
    }
  }

  function selectAllComments() {
    if (!commentsResult) return;
    selectedComments = [
      ...(commentsResult.failedChecks ?? []).map((check) => check.id),
      ...commentsResult.comments.map((comment) => comment.id),
    ];
  }

  function clearAllComments() {
    selectedComments = [];
  }

  async function submitCorrection() {
    if (
      startingCorrection ||
      commentsLoading ||
      commentsResult === null ||
      !commentsResult.open ||
      !commentsResult.upToDate ||
      selectedComments.length === 0
    ) {
      return;
    }
    const sentRunId = run.id;
    const epoch = stateEpoch;
    const request = correctionText;
    startingCorrection = true;
    let newRunId: string | null = null;
    try {
      newRunId = onStartCorrection
        ? await onStartCorrection(sentRunId, request)
        : null;
    } catch {
      newRunId = null;
    } finally {
      if (
        !destroyed &&
        stateEpoch === epoch &&
        run.id === sentRunId
      ) {
        startingCorrection = false;
      }
    }
    if (!newRunId) return;
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    correctionOpen = false;
    commentsResult = null;
    selectedComments = [];
    correctionNote = '';
  }

  async function focusRepositoryName(sentRunId: string, epoch: number) {
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    document.getElementById(`${uid}-repo-name`)?.focus();
  }

  async function openRepository() {
    if (creatingRepo || pushing) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    repoName = defaultRepositoryName(run.project.repo);
    repoFormOpen = true;
    await focusRepositoryName(sentRunId, epoch);
  }

  async function cancelRepository() {
    if (creatingRepo) return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    repoFormOpen = false;
    await tick();
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    document.getElementById(`${uid}-repository`)?.focus();
  }

  async function submitRepository() {
    if (creatingRepo || pushing || !onCreateRepository) return;
    const name = repoName.trim();
    if (name === '') return;
    const sentRunId = run.id;
    const epoch = stateEpoch;
    creatingRepo = true;
    let ok = false;
    try {
      ok = (await onCreateRepository(sentRunId, name)) !== false;
    } catch {
      ok = false;
    } finally {
      if (!destroyed && stateEpoch === epoch && run.id === sentRunId) {
        creatingRepo = false;
      }
    }
    if (!ok) return;
    if (destroyed || stateEpoch !== epoch || run.id !== sentRunId) return;
    repoFormOpen = false;
  }
</script>

{#snippet barNotices()}
  {#if ownsNotices}
    <ul class="bar-notices">
      {#if errorInfo}
        <li class="bar-notice error" role="alert" data-notice="push-error">
          <div class="notice-body">
            <p>{errorInfo.first}</p>
            {#if errorInfo.detail}
              <details class="git-detail">
                <summary>Detalle de git</summary>
                <pre>{errorInfo.detail}</pre>
              </details>
            {/if}
          </div>
        </li>
      {/if}
      {#if prErrorInfo}
        <li
          class="bar-notice error"
          role="alert"
          data-notice="pull-request-error"
        >
          <div class="notice-body">
            <p>{prErrorInfo.first}</p>
            {#if prErrorInfo.detail}
              <details class="git-detail">
                <summary>Detalle de gh</summary>
                <pre>{prErrorInfo.detail}</pre>
              </details>
            {/if}
          </div>
        </li>
      {/if}
      {#if correctionErrorInfo}
        <li
          class="bar-notice error"
          role="alert"
          data-notice="correction-error"
        >
          <div class="notice-body">
            <p>{correctionErrorInfo.first}</p>
            {#if correctionErrorInfo.detail}
              <details class="git-detail">
                <summary>Detalle de gh</summary>
                <pre>{correctionErrorInfo.detail}</pre>
              </details>
            {/if}
          </div>
        </li>
      {/if}
      {#if savedPullRequest && hasFailedChecks}
        <li
          class="bar-notice warning"
          role="status"
          data-notice="pull-request-checks"
        >
          <div class="notice-body">
            <p>
              {failedChecks.length === 1
                ? '1 comprobación falla en GitHub:'
                : `${failedChecks.length} comprobaciones fallan en GitHub:`}
            </p>
            <ul class="notice-items">
              {#each failedChecks as name, index (index)}
                <li>{name}</li>
              {/each}
            </ul>
          </div>
        </li>
      {/if}
    </ul>
  {/if}
  {#if notices}
    {@render notices()}
  {/if}
{/snippet}

{#snippet formContent()}
  <PullRequestForm
    id={`${uid}-pr`}
    {title}
    {body}
    draft={draftOption}
    repo={draft?.repo ?? ''}
    base={draft?.base ?? ''}
    head={draft?.head ?? ''}
    disabled={sendingPullRequest}
    onTitleChange={(value) => (title = value)}
    onBodyChange={(value) => (body = value)}
    onDraftChange={(value) => (draftOption = value)}
    onSubmit={() => void submitPullRequest()}
  />
{/snippet}

{#snippet commentsContent()}
  <PullRequestComments
    id={`${uid}-comments`}
    runId={run.id}
    loading={commentsLoading}
    result={commentsResult}
    selected={selectedComments}
    note={correctionNote}
    requestText={correctionText}
    disabled={startingCorrection}
    onToggle={toggleComment}
    onSelectAll={selectAllComments}
    onClearAll={clearAllComments}
    onNoteChange={(value) => (correctionNote = value)}
  />
{/snippet}

{#snippet problemContent()}
  <div class="pull-request-problem">
    <p>
      Para crearla desde aquí instala la CLI de GitHub (gh) e inicia sesión con
      gh auth login.
    </p>
  </div>
{/snippet}

{#snippet repositoryFormContent()}
  <div class="decision-form repository-form">
    <div class="field">
      <label for={`${uid}-repo-name`}>Nombre</label>
      <input
        id={`${uid}-repo-name`}
        type="text"
        value={repoName}
        oninput={(event) => (repoName = event.currentTarget.value)}
        disabled={creatingRepo || pushing}
        aria-describedby={`${uid}-repo-note`}
      />
    </div>
    <p id={`${uid}-repo-note`} class="hint repository-note">
      {repositoryNote}
    </p>
  </div>
{/snippet}

{#snippet actionsContent()}
  {#if correctionOpen}
    <button
      type="button"
      onclick={() => void openLink('pullRequest')}
      disabled={opening}
    >
      Abrir en GitHub
    </button>
    <button
      type="button"
      onclick={() => void cancelCorrection()}
      disabled={startingCorrection}
    >
      Cancelar
    </button>
    {#if !correctionStartHidden}
      <button
        type="button"
        class="primary"
        onclick={() => void submitCorrection()}
        disabled={startingCorrection || commentsLoading || !correctionCanStart}
      >
        Empezar corrección
      </button>
    {/if}
  {:else if repositoryMode}
    {#if repoFormOpen}
      <button
        type="button"
        onclick={() => void cancelRepository()}
        disabled={creatingRepo || pushing}
      >
        Cancelar
      </button>
      <button
        type="button"
        class="primary"
        onclick={() => void submitRepository()}
        disabled={creatingRepo || pushing || repoName.trim() === ''}
      >
        {creatingRepo ? 'Creando…' : 'Crear y subir'}
      </button>
    {:else}
      <button
        type="button"
        class="primary"
        id={`${uid}-repository`}
        onclick={() => void openRepository()}
        disabled={creatingRepo || pushing}
      >
        Crear repositorio en GitHub
      </button>
    {/if}
  {:else if stateName === 'correcting' || stateName === 'correctingFailed'}
    <button
      type="button"
      class="primary"
      onclick={() => void submitPush()}
      disabled={!correctionHasDestination}
    >
      Subir a la pull request
    </button>
    <button
      type="button"
      onclick={() => void submitPush(true)}
      disabled={!correctionHasDestination}
    >
      Subir como rama aparte
    </button>
  {:else if stateName === 'correctingPush'}
    <button type="button" class="primary" disabled>
      Subir a la pull request
    </button>
    <button type="button" disabled>Subir como rama aparte</button>
  {:else if stateName === 'question' || stateName === 'failed'}
    {#if targets.length > 1}
      <div class="remote-field">
        <label for={uid}>Remoto</label>
        <select id={uid} bind:value={selectedRemote}>
          {#each targets as target (target.name)}
            <option value={target.name}>{target.name}</option>
          {/each}
        </select>
      </div>
    {/if}
    <button
      type="button"
      class="primary"
      onclick={() => void submitPush()}
      disabled={!canPush}
    >
      {stateName === 'failed' && !isProject ? 'Reintentar' : 'Subir rama'}
    </button>
  {:else if stateName === 'pushing'}
    <button type="button" class="primary" disabled>Subir rama</button>
  {:else if stateName === 'pushed'}
    {#if pushed?.links}
      <button
        type="button"
        onclick={() => void openLink('branch')}
        disabled={opening}
      >
        Ver la rama
      </button>
      {#if github}
        {#if savedPullRequest}
          <button
            type="button"
            onclick={() => void openLink('pullRequest')}
            disabled={opening}
          >
            Abrir en GitHub
          </button>
          <button
            type="button"
            onclick={() => void refreshPullRequest()}
            disabled={refreshingLocally || refreshingPullRequest}
          >
            Actualizar
          </button>
          {#if canCorrectComments}
            <button
              type="button"
              id={`${uid}-correct`}
              onclick={() => void openCorrection()}
              disabled={loadingDraft || sending}
            >
              Corregir
            </button>
          {/if}
        {:else}
          <button
            type="button"
            onclick={() => void openLink('pullRequest')}
            disabled={opening}
          >
            Abrir en el navegador
          </button>
          {#if prFormOpen}
            <button
              type="button"
              onclick={() => void cancelForm()}
              disabled={sendingPullRequest}
            >
              Cancelar
            </button>
            <button
              type="button"
              class="primary"
              onclick={() => void submitPullRequest()}
              disabled={
                sendingPullRequest || !canCreatePullRequest(title, body)
              }
            >
              Crear
            </button>
          {:else}
            <button
              type="button"
              id={`${uid}-request`}
              onclick={() => void openForm()}
              disabled={loadingDraft || sending}
            >
              Crear pull request
            </button>
          {/if}
        {/if}
      {:else}
        <button
          type="button"
          onclick={() => void openLink('pullRequest')}
          disabled={opening}
        >
          Crear pull request
        </button>
      {/if}
    {/if}
  {/if}
  {#if copyActions && !correctionOpen}
    {@render copyActions()}
  {/if}
{/snippet}

<DecisionBar
  title={barTitle}
  note={barNote}
  tone="done"
  noticeCount={totalNoticeCount}
  notices={hasNotices ? barNotices : undefined}
  form={repositoryMode && repoFormOpen
    ? repositoryFormContent
    : prFormOpen
      ? formContent
      : correctionOpen
        ? commentsContent
        : notInstalled && savedPullRequest === null
          ? problemContent
          : undefined}
  actions={actionsContent}
/>

<style>
  .remote-field {
    display: inline-flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-width: 0;
  }

  .remote-field label {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .remote-field select {
    max-width: 100%;
    min-width: 0;
  }

  .repository-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    padding-bottom: 12px;
  }

  .repository-form input {
    max-width: 100%;
    min-width: 0;
  }

  .repository-note {
    margin: 0;
    overflow-wrap: anywhere;
  }

  :global(.decision-heading) {
    min-width: 0;
  }

  :global(.decision-note) {
    overflow-wrap: anywhere;
  }

  .bar-notices {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0 0 10px;
    list-style: none;
  }

  .bar-notice {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    min-width: 0;
    padding: 2px 0 2px 12px;
    border-left: 3px solid var(--linea);
    overflow-wrap: anywhere;
  }

  .bar-notice.warning {
    border-left-color: var(--ojo);
  }

  .bar-notice.error {
    border-left-color: var(--ojo);
    color: var(--ojo);
  }

  .notice-body {
    flex: 1;
    min-width: 0;
  }

  .notice-body p {
    margin: 0;
  }

  .notice-items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 2px 0 0;
    padding-left: 1.2em;
    min-width: 0;
  }

  .notice-items li {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .pull-request-problem {
    min-width: 0;
    padding-bottom: 12px;
  }

  .pull-request-problem p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .git-detail {
    margin-top: 6px;
    min-width: 0;
    color: var(--tinta);
  }

  .git-detail summary {
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  .git-detail pre {
    max-height: 10rem;
    max-width: 100%;
    margin: 6px 0 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--cod);
    color: var(--tinta);
    font: 12px/1.45 ui-monospace, SFMono-Regular, Menlo, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    overflow-y: auto;
    position: relative;
    user-select: text;
  }
</style>
