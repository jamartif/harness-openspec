<script module lang="ts">
  let nextDeliveredDecisionId = 0;
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { PushedLinkTarget, Remote, Run } from './api';
  import DecisionBar from './DecisionBar.svelte';

  type Props = {
    run: Run;
    targets?: Remote[];
    pushing?: boolean;
    error?: string | null;
    notices?: Snippet;
    noticeCount?: number;
    copyActions?: Snippet;
    onPush: (remote: string) => Promise<boolean> | boolean | void;
    onOpen: (target: PushedLinkTarget) => Promise<void> | void;
  };

  let {
    run,
    targets = [],
    pushing = false,
    error = null,
    notices,
    noticeCount = 0,
    copyActions,
    onPush,
    onOpen,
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

  onDestroy(() => {
    destroyed = true;
  });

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
  const errorInfo = $derived.by(() => {
    if (error === null || error.trim() === '') return null;
    const lines = error.split(/\r?\n/);
    const first = (lines[0] ?? '').trim();
    const detail = lines.slice(1).join('\n').trim();
    if (first === '') return { first: error.trim(), detail: '' };
    return { first, detail };
  });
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
        return 'Rama subida';
      default:
        return 'Entregada';
    }
  });
  const barNote = $derived.by(() => {
    switch (stateName) {
      case 'pushed':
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
  const hasNotices = $derived(
    errorInfo !== null || noticeCount > 0 || notices !== undefined,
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
</script>

{#snippet barNotices()}
  {#if errorInfo}
    <ul class="bar-notices">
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
    </ul>
  {/if}
  {#if notices}
    {@render notices()}
  {/if}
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
      <button
        type="button"
        onclick={() => void openLink('pullRequest')}
        disabled={opening}
      >
        Crear pull request
      </button>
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
  noticeCount={noticeCount + (errorInfo ? 1 : 0)}
  notices={hasNotices ? barNotices : undefined}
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
