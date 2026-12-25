<script module lang="ts">
  let nextDeliveredDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type {
    PullRequestDraft,
    PushedLinkTarget,
    Remote,
    Run,
  } from './api';
  import DecisionBar from './DecisionBar.svelte';
  import PullRequestForm from './PullRequestForm.svelte';
  import {
    canCreatePullRequest,
    isGitHubPushed,
    pullRequestSummary,
  } from './pullRequest';

  type Props = {
    run: Run;
    targets?: Remote[];
    pushing?: boolean;
    error?: string | null;
    pullRequestError?: string | null;
    refreshingPullRequest?: boolean;
    notices?: Snippet;
    noticeCount?: number;
    copyActions?: Snippet;
    onPush: (remote: string) => Promise<boolean> | boolean | void;
    onOpen: (target: PushedLinkTarget) => Promise<void> | void;
    onPullRequestDraft?: (id: string) => Promise<PullRequestDraft | null>;
    onCreatePullRequest?: (
      id: string,
      title: string,
      body: string,
      draft: boolean,
    ) => Promise<boolean>;
    onRefreshPullRequest?: (id: string) => Promise<boolean | void>;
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
    pushing = false,
    error = null,
    pullRequestError = null,
    refreshingPullRequest = false,
    notices,
    noticeCount = 0,
    copyActions,
    onPush,
    onOpen,
    onPullRequestDraft,
    onCreatePullRequest,
    onRefreshPullRequest,
  }: Props = $props();

  const uid = `delivered-remote-${++nextDeliveredDecisionId}`;

  function defaultRemote(list: Remote[]): string {
    return list.find((remote) => remote.name === 'origin')?.name ??
      list[0]?.name ??
      '';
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
  let stateEpoch = 0;

  onDestroy(() => {
    destroyed = true;
    stateEpoch += 1;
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
  const github = $derived(isGitHubPushed(pushed));
  const savedPullRequest = $derived(
    github ? run.pullRequest ?? null : null,
  );
  const notInstalled = $derived(draft?.problem === 'notInstalled');
  const prFormOpen = $derived(
    github && savedPullRequest === null && !notInstalled && formOpen,
  );
  const errorInfo = $derived(parseError(error));
  const prErrorInfo = $derived(parseError(pullRequestError));
  const failedChecks = $derived(savedPullRequest?.checks.failed ?? []);
  const hasFailedChecks = $derived(failedChecks.length > 0);
  const currentRemote = $derived(
    targets.find((remote) => remote.name === selectedRemote) ?? null,
  );
  const stateName = $derived.by(
    (): 'question' | 'pushing' | 'failed' | 'pushed' | 'delivered' => {
      if (pushed) return 'pushed';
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
      case 'question':
      case 'failed':
        return '¿Subo también la rama?';
      case 'pushing':
        return 'Subiendo la rama…';
      case 'pushed':
        if (savedPullRequest) return `Pull request #${savedPullRequest.number}`;
        if (prFormOpen) return 'Crear pull request';
        return 'Rama subida';
      default:
        return 'Entregada';
    }
  });
  const barNote = $derived.by((): string | undefined => {
    switch (stateName) {
      case 'pushed':
        if (savedPullRequest) return pullRequestSummary(savedPullRequest);
        if (prFormOpen) return undefined;
        return `harness/${run.id} en ${pushed?.remote ?? ''}`;
      case 'pushing':
        return currentRemote?.name ?? selectedRemote;
      case 'question':
      case 'failed': {
        const name = currentRemote?.name ?? selectedRemote;
        const url = currentRemote?.url ?? '';
        return url
          ? `harness/${run.id} irá a ${name} (${url}). No se hace merge.`
          : `harness/${run.id} irá a ${name}. No se hace merge.`;
      }
      default:
        return `harness/${run.id}`;
    }
  });
  const ownsNotices = $derived(
    errorInfo !== null ||
      prErrorInfo !== null ||
      (savedPullRequest !== null && hasFailedChecks),
  );
  const hasNotices = $derived(
    ownsNotices || noticeCount > 0 || notices !== undefined,
  );
  const totalNoticeCount = $derived(
    noticeCount +
      (errorInfo ? 1 : 0) +
      (prErrorInfo ? 1 : 0) +
      (savedPullRequest !== null && hasFailedChecks ? 1 : 0),
  );

  async function submitPush() {
    if (stateName === 'pushing' || !canPush) return;
    const sentRunId = run.id;
    const sentRemote = selectedRemote;
    sending = true;
    try {
      await onPush(sentRemote);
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

{#snippet problemContent()}
  <div class="pull-request-problem">
    <p>
      Para crearla desde aquí instala la CLI de GitHub (gh) e inicia sesión con
      gh auth login.
    </p>
  </div>
{/snippet}

{#snippet actionsContent()}
  {#if stateName === 'question' || stateName === 'failed'}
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
      {stateName === 'failed' ? 'Reintentar' : 'Subir rama'}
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
  {#if copyActions}
    {@render copyActions()}
  {/if}
{/snippet}

<DecisionBar
  title={barTitle}
  note={barNote}
  tone="done"
  noticeCount={totalNoticeCount}
  notices={hasNotices ? barNotices : undefined}
  form={prFormOpen
    ? formContent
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
