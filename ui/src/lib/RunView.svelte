<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    approvalView,
    decideRun,
    discardRun,
    getRun,
    pauseRun,
    resumeRun,
    retryRun,
    reviseRun,
    runEvents,
    toAppError,
    type ApprovalView,
    type CallRecord,
    type ChangedFile,
    type Models,
    type Phase,
    type Role,
    type Run,
    type RunDetails,
    type RunEvent,
  } from './api';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import HelpPanel from './HelpPanel.svelte';
  import ReproductionEvidence from './ReproductionEvidence.svelte';
  import ResultApproval from './ResultApproval.svelte';
  import SpecApproval from './SpecApproval.svelte';
  import { isWorkPhase, runStatusText } from './phases';

  type Props = {
    runId: string;
    projectName?: string;
    onRunChanged?: () => void;
    onBack?: () => void;
    onOpenProjectSettings?: () => void;
  };

  let { runId, onBack, onOpenProjectSettings }: Props = $props();

  const STEPS = [
    'Preparar',
    'Proponer',
    'Revisar propuesta',
    'Tu aprobación',
    'Implementar',
    'Revisar resultado',
    'Tu aprobación',
    'Entregar',
  ] as const;

  const ROLE_LABELS: Record<Role, string> = {
    drafter: 'Redactar',
    reviewer: 'Revisar',
    implementer: 'Implementar',
  };

  const FILE_STATUS_LABELS: Record<ChangedFile['status'], string> = {
    added: 'añadido',
    modified: 'modificado',
    deleted: 'eliminado',
    renamed: 'renombrado',
  };

  const EVENT_KIND_LABELS: Record<RunEvent['kind'], string> = {
    info: 'Información',
    warning: 'Aviso',
    error: 'Error',
  };

  let run = $state<Run | null>(null);
  let working = $state(false);
  let workingSince = $state<string | null>(null);
  let lastError = $state<string | null>(null);
  let initialLoading = $state(true);
  let initialLoadError = $state<string | null>(null);
  let queryError = $state<string | null>(null);
  let events = $state<RunEvent[]>([]);
  let approval = $state<ApprovalView | null>(null);
  let approvalLoading = $state(false);
  let approvalError = $state<string | null>(null);
  let staleNotice = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let actionFieldErrors = $state<Record<string, string>>({});
  let pausing = $state(false);
  let resuming = $state(false);
  let retrying = $state(false);
  let revising = $state(false);
  let submitting = $state(false);
  let discarding = $state(false);
  let confirmDiscard = $state(false);
  let discardError = $state<string | null>(null);
  let nowMs = $state(Date.now());
  let copyMessage = $state<string | null>(null);
  let copyError = $state<string | null>(null);
  let eventsEl = $state<HTMLDivElement | undefined>(undefined);

  let destroyed = false;
  let generation = 0;
  let currentRunId = untrack(() => runId);
  let inFlight = false;
  let activeCycleId = 0;
  let nextCycleId = 0;
  let queuedImmediate = false;
  let actionFollowUpPending = false;
  let approvalRequestId = 0;
  let pollTimer: ReturnType<typeof setTimeout> | null = null;
  let clockTimer: ReturnType<typeof setInterval> | null = null;

  function clearPollTimer() {
    if (pollTimer !== null) {
      clearTimeout(pollTimer);
      pollTimer = null;
    }
  }

  function stopClock() {
    if (clockTimer !== null) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  }

  function startClock() {
    if (clockTimer !== null) return;
    clockTimer = setInterval(() => {
      nowMs = Date.now();
    }, 1000);
  }

  function syncClock() {
    if (!destroyed && working && workingSince !== null) {
      nowMs = Date.now();
      startClock();
    } else {
      stopClock();
    }
  }

  function stepIndexForPhase(phase: Phase): number | null {
    switch (phase.name) {
      case 'preparing':
        return 0;
      case 'drafting':
        return 1;
      case 'reviewingSpec':
        return 2;
      case 'awaitingSpec':
        return 3;
      case 'implementing':
        return 4;
      case 'reviewingDiff':
        return 5;
      case 'awaitingResult':
        return 6;
      case 'delivering':
        return 7;
      case 'delivered':
        return 7;
      default:
        return null;
    }
  }

  function roleForPhase(
    phase: Phase,
  ): { role: keyof Models; label: string } | null {
    switch (phase.name) {
      case 'drafting':
        return { role: 'drafter', label: 'Redactar' };
      case 'reviewingSpec':
        return { role: 'reviewer', label: 'Revisar' };
      case 'implementing':
        return { role: 'implementer', label: 'Implementar' };
      case 'reviewingDiff':
        return { role: 'reviewer', label: 'Revisar' };
      default:
        return null;
    }
  }

  const currentStepIndex = $derived.by(() => {
    if (!run) return null;
    if (run.phase.name === 'needsHelp') {
      return run.help ? stepIndexForPhase(run.help.resumePhase) : null;
    }
    return stepIndexForPhase(run.phase);
  });

  const currentStepLabel = $derived.by(() => {
    if (!run) return '';
    if (run.phase.name === 'discarded') return 'Descartada';
    if (currentStepIndex !== null) return STEPS[currentStepIndex];
    if (run.phase.name === 'needsHelp' && run.help) {
      return phaseStepLabel(run.help.resumePhase);
    }
    return phaseStepLabel(run.phase);
  });

  function phaseStepLabel(phase: Phase): string {
    const index = stepIndexForPhase(phase);
    if (index !== null) return STEPS[index];
    switch (phase.name) {
      case 'needsHelp':
        return 'Necesita ayuda';
      case 'discarded':
        return 'Descartada';
      default:
        return '';
    }
  }

  const progressDetail = $derived.by(() => {
    if (!run) return '';
    const parts: string[] = [];
    if (run.phase.name === 'needsHelp') {
      parts.push(`Se detuvo en: ${currentStepLabel}`);
    } else if (run.phase.name === 'discarded') {
      parts.push('Ejecución descartada');
    } else {
      parts.push(`Paso: ${currentStepLabel}`);
    }
    if (run.phase.name === 'implementing') {
      const total = run.change?.tasks.length ?? 0;
      const number = run.phase.task + 1;
      const task = run.change?.tasks[run.phase.task];
      const isReproduction = (task?.reproduces?.length ?? 0) > 0;
      const taskText =
        total > 0 ? `Tarea ${number} de ${total}` : `Tarea ${number}`;
      parts.push(
        isReproduction ? `${taskText}: Reproducir el bug` : taskText,
      );
      if (run.phase.attempt > 1) {
        parts.push(`Intento ${run.phase.attempt}`);
      }
    }
    return parts.join(' · ');
  });

  const workingRole = $derived.by(() => {
    if (!run) return null;
    const role = roleForPhase(run.phase);
    if (!role) return null;
    return { ...role, choice: run.models[role.role] };
  });

  const elapsedText = $derived.by(() => {
    if (!working || workingSince === null) return null;
    const start = Date.parse(workingSince);
    if (Number.isNaN(start)) return null;
    const totalSeconds = Math.max(
      0,
      Math.floor((nowMs - start) / 1000),
    );
    if (totalSeconds < 60) return `${totalSeconds} s`;
    const minutes = Math.floor(totalSeconds / 60);
    const seconds = totalSeconds % 60;
    if (minutes < 60) return `${minutes} min ${seconds} s`;
    const hours = Math.floor(minutes / 60);
    const remainingMinutes = minutes % 60;
    return `${hours} h ${remainingMinutes} min`;
  });

  const commandsText = $derived(run ? deliveryCommands(run).join('\n') : '');

  const awaitingSpec = $derived(run?.phase.name === 'awaitingSpec');
  const awaitingResult = $derived(run?.phase.name === 'awaitingResult');
  const needsHelp = $derived(run?.phase.name === 'needsHelp');
  const delivered = $derived(run?.phase.name === 'delivered');
  const discarded = $derived(run?.phase.name === 'discarded');
  const workingNow = $derived(
    run !== null && isWorkPhase(run.phase) && working,
  );
  const pausedNow = $derived(
    run !== null && isWorkPhase(run.phase) && !working,
  );
  const canDiscard = $derived(
    run !== null &&
      run.phase.name !== 'delivered' &&
      run.phase.name !== 'discarded' &&
      !(isWorkPhase(run.phase) && working),
  );

  function shellQuoteAlways(value: string): string {
    return `'${value.replace(/'/g, `'\\''`)}'`;
  }

  function shellQuote(value: string): string {
    if (
      value !== '' &&
      /^[A-Za-z0-9\-_./:@%+=,]+$/.test(value)
    ) {
      return value;
    }
    return shellQuoteAlways(value);
  }

  function deliveryCommands(source: Run): string[] {
    const branch = `harness/${source.id}`;
    const repo = shellQuoteAlways(source.project.repo);
    const base = shellQuote(source.project.baseBranch);
    const branchArg = shellQuote(branch);
    return [
      `git -C ${repo} switch ${branchArg}`,
      `git -C ${repo} log --oneline ${base}..${branchArg}`,
      `git -C ${repo} diff ${base}...${branchArg}`,
    ];
  }

  function formatNumber(value: number | null): string {
    return value === null ? 'desconocido' : String(value);
  }

  function formatCost(value: number | null): string {
    return value === null ? 'desconocido' : `${value.toFixed(4)} USD`;
  }

  function totalCostText(calls: CallRecord[]): string {
    const unknown = calls.filter((call) => call.usage.costUsd === null).length;
    const known = calls.filter((call) => call.usage.costUsd !== null);
    const total = known.reduce(
      (sum, call) => sum + (call.usage.costUsd ?? 0),
      0,
    );
    const totalText = known.length > 0 ? `${total.toFixed(4)} USD` : 'desconocido';
    const noun = unknown === 1 ? 'llamada' : 'llamadas';
    return `Coste total: ${totalText} (${unknown} ${noun} sin coste informado)`;
  }

  function clearApproval() {
    approvalRequestId += 1;
    approval = null;
    approvalLoading = false;
    approvalError = null;
  }

  async function loadApproval(gen: number, id: string) {
    const requestId = ++approvalRequestId;
    approvalLoading = true;
    approvalError = null;
    approval = null;
    try {
      const view = await approvalView(id);
      if (
        destroyed ||
        gen !== generation ||
        requestId !== approvalRequestId ||
        id !== currentRunId
      ) {
        return;
      }
      approval = view;
      run = view.run;
      approvalLoading = false;
      approvalError = null;
    } catch (error) {
      if (
        destroyed ||
        gen !== generation ||
        requestId !== approvalRequestId ||
        id !== currentRunId
      ) {
        return;
      }
      approval = null;
      approvalLoading = false;
      approvalError = toAppError(error).message;
    }
  }

  function syncApprovalForPhase(next: Run, gen: number) {
    const awaiting =
      next.phase.name === 'awaitingSpec' ||
      next.phase.name === 'awaitingResult';
    if (!awaiting) {
      clearApproval();
      staleNotice = null;
      return;
    }
    if (
      approval &&
      approval.run.id === next.id &&
      approval.run.phase.name === next.phase.name
    ) {
      run = approval.run;
      return;
    }
    if (approvalLoading || approvalError !== null) return;
    if (approval) clearApproval();
    void loadApproval(gen, next.id);
  }

  function retryApproval() {
    if (destroyed || !run) return;
    void loadApproval(generation, currentRunId);
  }

  function isNearBottom(element: HTMLElement | undefined): boolean {
    if (!element) return true;
    return element.scrollHeight - element.scrollTop - element.clientHeight <= 24;
  }

  function appendEvents(after: number, incoming: RunEvent[]) {
    if (incoming.length === 0) return;
    const next = [...events];
    let changed = false;
    for (let index = 0; index < incoming.length; index += 1) {
      const position = after + index;
      if (position < next.length) continue;
      if (position > next.length) break;
      next.push(incoming[index]);
      changed = true;
    }
    if (!changed) return;
    const stick = isNearBottom(eventsEl);
    events = next;
    if (stick) {
      void tick().then(() => {
        if (!destroyed && eventsEl) {
          eventsEl.scrollTop = eventsEl.scrollHeight;
        }
      });
    }
  }

  function requestCycle(
    gen: number,
    options: { followUp?: boolean; invalidateCycle?: boolean } = {},
  ) {
    if (destroyed || gen !== generation) return;
    if (options.followUp) actionFollowUpPending = true;
    clearPollTimer();
    if (inFlight) {
      if (options.invalidateCycle) {
        activeCycleId = -1;
      }
      queuedImmediate = true;
      return;
    }
    void runCycle(gen);
  }

  async function runCycle(gen: number) {
    if (destroyed || gen !== generation || inFlight) return;
    inFlight = true;
    const cycleId = ++nextCycleId;
    activeCycleId = cycleId;
    const id = currentRunId;
    const hadRun = run !== null;
    const wasWorking = working || actionFollowUpPending;
    let detailsOk = false;
    let invalidated = false;
    let cycleError: string | null = null;
    let shouldPoll = false;

    try {
      const details: RunDetails = await getRun(id);
      if (destroyed || gen !== generation || activeCycleId !== cycleId) {
        invalidated = true;
      } else {
        run = details.run;
        working = details.working;
        workingSince = details.workingSince;
        lastError = details.lastError;
        initialLoading = false;
        initialLoadError = null;
        nowMs = Date.now();
        syncClock();
        detailsOk = true;
        syncApprovalForPhase(details.run, gen);
        if (details.working) {
          actionFollowUpPending = false;
        }
      }
    } catch (error) {
      if (destroyed || gen !== generation || activeCycleId !== cycleId) {
        invalidated = true;
      } else {
        cycleError = toAppError(error).message;
      }
    }

    if (!invalidated && (detailsOk || hadRun || wasWorking)) {
      const after = events.length;
      try {
        const response = await runEvents(id, after);
        if (destroyed || gen !== generation || activeCycleId !== cycleId) {
          invalidated = true;
        } else {
          appendEvents(after, response.events);
        }
      } catch (error) {
        if (destroyed || gen !== generation || activeCycleId !== cycleId) {
          invalidated = true;
        } else if (cycleError === null) {
          cycleError = toAppError(error).message;
        }
      }
    }

    if (
      !invalidated &&
      !destroyed &&
      gen === generation &&
      activeCycleId === cycleId
    ) {
      if (cycleError !== null) {
        if (!hadRun && !detailsOk) {
          initialLoading = false;
          initialLoadError = cycleError;
        } else {
          queryError = cycleError;
        }
      } else if (detailsOk) {
        queryError = null;
      }

      if (detailsOk) {
        if (working) {
          shouldPoll = true;
        } else if (actionFollowUpPending) {
          actionFollowUpPending = false;
          shouldPoll = true;
        } else if (wasWorking && cycleError !== null) {
          shouldPoll = true;
        }
      } else if (wasWorking || actionFollowUpPending) {
        shouldPoll = true;
      }
    }

    if (gen === generation) {
      inFlight = false;
      if (destroyed) {
        activeCycleId = 0;
        clearPollTimer();
        stopClock();
        return;
      }
      if (queuedImmediate) {
        queuedImmediate = false;
        activeCycleId = 0;
        void runCycle(gen);
        return;
      }
      if (invalidated) {
        activeCycleId = 0;
        return;
      }
      activeCycleId = 0;
      if (shouldPoll) {
        clearPollTimer();
        pollTimer = setTimeout(() => {
          pollTimer = null;
          if (!destroyed && gen === generation) {
            void runCycle(gen);
          }
        }, 1000);
      } else {
        clearPollTimer();
      }
    }
  }

  function startForRun(id: string) {
    clearPollTimer();
    stopClock();
    currentRunId = id;
    generation += 1;
    inFlight = false;
    activeCycleId = 0;
    queuedImmediate = false;
    actionFollowUpPending = false;
    approvalRequestId += 1;
    run = null;
    working = false;
    workingSince = null;
    lastError = null;
    initialLoading = true;
    initialLoadError = null;
    queryError = null;
    events = [];
    approval = null;
    approvalLoading = false;
    approvalError = null;
    staleNotice = null;
    actionError = null;
    actionFieldErrors = {};
    pausing = false;
    resuming = false;
    retrying = false;
    revising = false;
    submitting = false;
    discarding = false;
    confirmDiscard = false;
    discardError = null;
    nowMs = Date.now();
    copyMessage = null;
    copyError = null;
    requestCycle(generation, { followUp: false });
  }

  onMount(() => {
    destroyed = false;
    startForRun(currentRunId);
  });

  $effect(() => {
    const id = runId;
    untrack(() => {
      if (id !== currentRunId) {
        startForRun(id);
      }
    });
  });

  onDestroy(() => {
    destroyed = true;
    generation += 1;
    approvalRequestId += 1;
    clearPollTimer();
    stopClock();
  });

  function retryInitialLoad() {
    if (destroyed) return;
    initialLoading = true;
    initialLoadError = null;
    requestCycle(generation, { invalidateCycle: true });
  }

  function manualRefresh() {
    if (destroyed) return;
    requestCycle(generation, { invalidateCycle: true });
  }

  async function handlePause() {
    if (pausing || !run) return;
    const gen = generation;
    const id = currentRunId;
    pausing = true;
    actionError = null;
    try {
      await pauseRun(id);
      if (!destroyed && gen === generation && id === currentRunId) {
        requestCycle(gen, { invalidateCycle: true });
      }
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        actionError = toAppError(error).message;
      }
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        pausing = false;
      }
    }
  }

  async function handleResume() {
    if (resuming || !run) return;
    const gen = generation;
    const id = currentRunId;
    resuming = true;
    actionError = null;
    try {
      await resumeRun(id);
      if (!destroyed && gen === generation && id === currentRunId) {
        requestCycle(gen, {
          followUp: true,
          invalidateCycle: true,
        });
      }
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        actionError = toAppError(error).message;
      }
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        resuming = false;
      }
    }
  }

  async function handleApprove(): Promise<boolean> {
    if (submitting || !approval) return false;
    const gen = generation;
    const id = currentRunId;
    const tree = approval.tree;
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideRun(id, { kind: 'approve', tree });
      if (!destroyed && gen === generation && id === currentRunId) {
        clearApproval();
        requestCycle(gen, { followUp: true, invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        const appError = toAppError(error);
        if (appError.code === 'stale') {
          staleNotice =
            'El contenido ha cambiado desde que se mostró. Se ha cargado la versión actual; revísala y vuelve a decidir.';
          await loadApproval(gen, id);
        } else {
          actionError = appError.message;
        }
      }
      return false;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        submitting = false;
      }
    }
  }

  async function handleRequestChanges(
    scope: 'code' | 'spec',
    comment: string,
  ): Promise<boolean> {
    if (submitting || !approval) return false;
    const trimmed = comment.trim();
    if (trimmed === '') return false;
    const gen = generation;
    const id = currentRunId;
    const tree = approval.tree;
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideRun(id, {
        kind: 'requestChanges',
        tree,
        comment: trimmed,
        scope,
      });
      if (!destroyed && gen === generation && id === currentRunId) {
        clearApproval();
        requestCycle(gen, { followUp: true, invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        const appError = toAppError(error);
        if (appError.code === 'stale') {
          staleNotice =
            'El contenido ha cambiado desde que se mostró. Se ha cargado la versión actual; revísala y vuelve a decidir.';
          await loadApproval(gen, id);
        } else {
          actionError = appError.message;
        }
      }
      return false;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        submitting = false;
      }
    }
  }

  async function handleRetry(models: Models | null): Promise<boolean> {
    if (retrying || !run) return false;
    const gen = generation;
    const id = currentRunId;
    retrying = true;
    actionError = null;
    actionFieldErrors = {};
    try {
      await retryRun(id, models);
      if (!destroyed && gen === generation && id === currentRunId) {
        requestCycle(gen, { followUp: true, invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        const appError = toAppError(error);
        actionError = appError.message;
        actionFieldErrors = appError.fields ?? {};
      }
      return false;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        retrying = false;
      }
    }
  }

  async function handleRevise(comment: string): Promise<boolean> {
    if (revising || !run) return false;
    const gen = generation;
    const id = currentRunId;
    revising = true;
    actionError = null;
    actionFieldErrors = {};
    try {
      await reviseRun(id, comment);
      if (!destroyed && gen === generation && id === currentRunId) {
        requestCycle(gen, { followUp: true, invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        const appError = toAppError(error);
        actionError = appError.message;
        actionFieldErrors = appError.fields ?? {};
      }
      return false;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        revising = false;
      }
    }
  }

  function openDiscard() {
    if (discarding) return;
    discardError = null;
    confirmDiscard = true;
  }

  function closeDiscard() {
    if (discarding) return;
    confirmDiscard = false;
    discardError = null;
  }

  async function confirmDiscardAction() {
    if (discarding || !run) return;
    const gen = generation;
    const id = currentRunId;
    discarding = true;
    discardError = null;
    try {
      await discardRun(id);
      if (!destroyed && gen === generation && id === currentRunId) {
        confirmDiscard = false;
        clearApproval();
        requestCycle(gen, { invalidateCycle: true });
      }
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        discardError = toAppError(error).message;
      }
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        discarding = false;
      }
    }
  }

  async function copyCommands() {
    copyMessage = null;
    copyError = null;
    try {
      const clipboard = globalThis.navigator?.clipboard;
      if (!clipboard || typeof clipboard.writeText !== 'function') {
        throw new Error('sin portapapeles');
      }
      await clipboard.writeText(commandsText);
      copyMessage = 'Órdenes copiadas.';
    } catch {
      copyError =
        'No se pudieron copiar las órdenes. Selecciona el texto y cópialo manualmente.';
    }
  }
</script>

{#snippet eventLog()}
  {#if events.length > 0}
    <div class="events">
      <h2 id="events-title">Sucesos</h2>
      <div
        class="events-scroll"
        role="region"
        aria-label="Sucesos"
        bind:this={eventsEl}
      >
        <ol class="event-list">
          {#each events as event, index (index)}
            <li class="event {event.kind}">
              <span class="event-kind">{EVENT_KIND_LABELS[event.kind]}</span>
              <span class="event-message">{event.message}</span>
            </li>
          {/each}
        </ol>
      </div>
    </div>
  {/if}
{/snippet}

<section class="run-view" aria-labelledby="run-view-title">
  {#if onBack}
    <button type="button" onclick={onBack}>Volver al proyecto</button>
  {/if}
  <h1 id="run-view-title">Ejecución</h1>

  {#if initialLoading && !run}
    <p class="notice" role="status">Cargando ejecución…</p>
  {:else if initialLoadError && !run}
    <div class="notice error" role="alert">
      <p>{initialLoadError}</p>
      <button type="button" onclick={retryInitialLoad}>Reintentar</button>
    </div>
  {:else if run}
    {#if !((awaitingSpec || awaitingResult) && approval === null)}
      <section class="run-card" aria-label="Petición y estado">
        <h2>Petición</h2>
        <p class="request">{run.request}</p>
        <p class="state">
          <span class="muted">Estado:</span>
          <strong class="status-text">
            {runStatusText(run.phase, working)}
          </strong>
        </p>
        {#if lastError}
          <p class="notice error" role="alert">{lastError}</p>
        {/if}
        {#if queryError}
          <div class="notice error" role="alert">
            <p>{queryError}</p>
            <button type="button" onclick={manualRefresh}>Reintentar</button>
          </div>
        {/if}
      </section>

      <section class="progress" aria-label="Progreso">
        <ol class="steps">
          {#each STEPS as step, index (index)}
            <li
              class:current={index === currentStepIndex}
              aria-current={index === currentStepIndex ? 'step' : undefined}
            >
              {step}
            </li>
          {/each}
        </ol>
        <p class="progress-detail" role="status">
          <span>{progressDetail}</span>
          {#if workingRole}
            <span> · Función: {workingRole.label}</span>
            <span>
              · CLI: <span class="model-cli">{workingRole.choice.cli}</span>
            </span>
            <span>
              · Modelo:
              <span class="model-name">{workingRole.choice.model}</span>
            </span>
          {/if}
        </p>
        {#if elapsedText}
          <p class="elapsed" aria-live="off">
            Tiempo trabajando: <span>{elapsedText}</span>
          </p>
        {/if}
      </section>
    {/if}

    {#if (workingNow || pausedNow) && !delivered && !discarded}
      {@render eventLog()}
    {/if}

    {#if workingNow}
      <section class="phase-actions" aria-label="Acciones">
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}
        <div class="working-actions">
          <button
            type="button"
            onclick={() => void handlePause()}
            disabled={pausing}
          >
            {pausing ? 'Pausando…' : 'Pausar'}
          </button>
          <p class="hint pause-note">
            Se conservan las tareas terminadas; el paso actual empezará de
            nuevo
          </p>
        </div>
      </section>
    {:else if pausedNow}
      <section class="phase-actions" aria-label="Acciones">
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}
        <div class="run-actions">
          <button
            type="button"
            class="primary"
            onclick={() => void handleResume()}
            disabled={resuming}
          >
            Continuar
          </button>
          <button
            type="button"
            class="danger"
            onclick={openDiscard}
            disabled={resuming || discarding}
          >
            Descartar
          </button>
        </div>
      </section>
    {:else if awaitingSpec || awaitingResult}
      <section class="approval-area" aria-label="Aprobación">
        {#if staleNotice}
          <p class="notice warning" role="status">{staleNotice}</p>
        {/if}
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}

        {#if approvalLoading || (approval === null && approvalError === null)}
          <p class="notice" role="status">
            {awaitingSpec
              ? 'Cargando propuesta…'
              : 'Cargando resultado…'}
          </p>
        {:else if approvalError}
          <div class="notice error" role="alert">
            <p>{approvalError}</p>
            <button type="button" onclick={retryApproval}>Reintentar</button>
          </div>
        {:else if approval && awaitingSpec}
          <SpecApproval
            view={approval}
            busy={submitting}
            onApprove={handleApprove}
            onRequestChanges={(_comment) =>
              handleRequestChanges('spec', _comment)}
            {onOpenProjectSettings}
          />
        {:else if approval && awaitingResult}
          <ResultApproval
            view={approval}
            busy={submitting}
            onApprove={handleApprove}
            onRequestChanges={handleRequestChanges}
          />
        {/if}

        {#if canDiscard}
          <div class="run-actions">
            <button
              type="button"
              class="danger"
              onclick={openDiscard}
              disabled={submitting || discarding}
            >
              Descartar
            </button>
          </div>
        {/if}
      </section>
    {:else if needsHelp}
      <section class="help-area" aria-label="Ayuda">
        {#if actionError}
          <p class="notice error" role="alert">{actionError}</p>
        {/if}
        <HelpPanel
          run={run}
          busy={retrying || revising}
          fieldErrors={actionFieldErrors}
          onRetry={handleRetry}
          onRevise={handleRevise}
          onOpenSettings={onOpenProjectSettings}
        />
        {#if canDiscard}
          <div class="run-actions">
            <button
              type="button"
              class="danger"
              onclick={openDiscard}
              disabled={retrying || revising || discarding}
            >
              Descartar
            </button>
          </div>
        {/if}
      </section>
    {:else if delivered}
      <section class="delivery" aria-labelledby="delivery-title">
        <h2 id="delivery-title">Entrega</h2>
        <p>
          Rama entregada: <code>harness/{run.id}</code>
        </p>
        <p>
          No se hace push ni merge, y la rama activa y los archivos del
          repositorio no han cambiado.
        </p>

        <section aria-labelledby="delivery-commands-title">
          <h3 id="delivery-commands-title">
            Órdenes para verla y compararla
          </h3>
          <pre class="commands">{commandsText}</pre>
          <div class="copy-row">
            <button type="button" onclick={() => void copyCommands()}>
              Copiar
            </button>
            {#if copyMessage}
              <span class="copy-message" role="status">{copyMessage}</span>
            {/if}
            {#if copyError}
              <span class="copy-error" role="alert">{copyError}</span>
            {/if}
          </div>
        </section>

        <section aria-labelledby="delivery-changes-title">
          <h3 id="delivery-changes-title">Qué ha cambiado</h3>
          {#if !run.result || run.result.files.length === 0}
            <p class="muted">Sin archivos cambiados.</p>
          {:else}
            <ul class="delivery-files">
              {#each run.result.files as file, index (index)}
                <li>
                  {#if file.status === 'renamed' && file.oldPath}
                    {file.oldPath} → {file.path}
                  {:else}
                    {file.path}
                  {/if}
                  ({FILE_STATUS_LABELS[file.status] ?? file.status})
                  {#if file.binary}
                    · binario: el contenido no se puede mostrar
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        {#if run.reproduction}
          <ReproductionEvidence
            reproduction={run.reproduction}
            resultChecks={run.result?.checks ?? []}
            reproductionChanged={run.result?.reproductionChanged ?? false}
            headingLevel={3}
          />
        {/if}

        <section aria-labelledby="delivery-usage-title">
          <h3 id="delivery-usage-title">Uso</h3>
          {#if run.calls.length === 0}
            <p class="muted">Sin llamadas a agentes.</p>
          {:else}
            <ul class="calls">
              {#each run.calls as call, index (index)}
                <li class="call">
                  <strong>{ROLE_LABELS[call.role] ?? call.role}</strong>
                  · {call.choice.cli} · {call.choice.model}
                  · {call.durationMs} ms · Tokens: entrada
                  {formatNumber(call.usage.inputTokens)}, salida
                  {formatNumber(call.usage.outputTokens)} · Coste:
                  {formatCost(call.usage.costUsd)} ·
                  {call.ok ? 'Correcta' : 'No terminada'}
                </li>
              {/each}
            </ul>
            <p class="total-cost">{totalCostText(run.calls)}</p>
          {/if}
        </section>
      </section>
    {:else if discarded}
      <p class="notice">La ejecución está descartada.</p>
    {/if}

    <!-- Si la ejecución espera al usuario, lo que se le pide va antes que el registro. -->
    {#if !workingNow && !pausedNow && !delivered && !discarded}
      {@render eventLog()}
    {/if}
  {:else}
    <p class="notice" role="status">No hay datos de la ejecución.</p>
  {/if}

  {#if run && canDiscard}
    <ConfirmDialog
      open={confirmDiscard}
      title="¿Descartar la ejecución?"
      confirmLabel="Descartar"
      danger
      busy={discarding}
      error={discardError}
      onConfirm={() => void confirmDiscardAction()}
      onCancel={closeDiscard}
    >
      <p>
        Se borra el trabajo no entregado de esta ejecución y no se puede
        deshacer. Los archivos de tu repositorio no se tocan.
      </p>
    </ConfirmDialog>
  {/if}
</section>

<style>
  .run-view {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 1rem;
    min-width: 0;
  }

  .run-view > button {
    align-self: flex-start;
  }

  .run-card,
  .progress,
  .events,
  .delivery,
  .approval-area,
  .help-area,
  .phase-actions {
    width: 100%;
    min-width: 0;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }

  .request {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .state {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0;
  }

  .steps {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem 0.5rem;
    margin: 0 0 0.75rem;
    padding: 0;
    list-style: none;
  }

  .steps li {
    padding: 0.2rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .steps li.current {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 700;
  }

  .progress-detail {
    margin: 0 0 0.35rem;
    overflow-wrap: anywhere;
  }

  .model-cli,
  .model-name {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
  }

  .elapsed {
    margin: 0;
    color: var(--muted);
  }

  .events-scroll {
    max-height: 16rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  .event-list {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin: 0;
    padding: 0.6rem 0.75rem;
    list-style: none;
  }

  .event {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    overflow-wrap: anywhere;
  }

  .event-kind {
    font-weight: 700;
  }

  .event.warning .event-kind {
    color: var(--problem);
  }

  .event.error .event-kind {
    color: var(--error);
  }

  .event-message {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .phase-actions,
  .approval-area,
  .help-area {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .working-actions,
  .run-actions,
  .copy-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem;
  }

  .pause-note {
    flex: 1 1 18rem;
    margin: 0;
  }

  .delivery {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .delivery h2,
  .delivery h3,
  .delivery p {
    margin: 0;
  }

  .commands {
    margin: 0.4rem 0 0.6rem;
    padding: 0.75rem;
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.9rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .copy-message {
    color: var(--muted);
  }

  .copy-error {
    color: var(--error);
    overflow-wrap: anywhere;
  }

  .delivery-files,
  .calls {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin: 0.4rem 0 0;
    padding-left: 1.25rem;
  }

  .delivery-files li,
  .calls li {
    overflow-wrap: anywhere;
  }

  .calls {
    list-style: none;
    padding-left: 0;
  }

  .call {
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }

  .total-cost {
    margin-top: 0.6rem;
    font-weight: 600;
  }
</style>
