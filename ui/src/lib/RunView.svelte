<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import {
    CLI_NAMES,
    approvalView,
    createPullRequest,
    createRepository,
    decideRun,
    decideScope,
    discardRun,
    dismissFindings,
    getRun,
    openPushed,
    pauseRun,
    pullRequestComments,
    pullRequestDraft,
    pushRun,
    pushTargets,
    refreshPullRequest,
    resumeRun,
    retryRun,
    reviseRun,
    runEvents,
    startCorrection,
    toAppError,
    type AgentOverride,
    type ApprovalView,
    type FindingRef,
    type Models,
    type Phase,
    type PullComments,
    type PullRequestDraft,
    type PushedLinkTarget,
    type Remote,
    type Review,
    type Run,
    type RunDetails,
    type RunEvent,
    type ScopeInput,
  } from './api';
  import ChecksList from './ChecksList.svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import DecisionBar from './DecisionBar.svelte';
  import DeliveredDecision from './DeliveredDecision.svelte';
  import DeliveredSummary from './DeliveredSummary.svelte';
  import DiffView from './DiffView.svelte';
  import Documents from './Documents.svelte';
  import HelpDecision from './HelpDecision.svelte';
  import HelpSummary from './HelpSummary.svelte';
  import ResultDecision from './ResultDecision.svelte';
  import ResultSummary from './ResultSummary.svelte';
  import Reviews, {
    latestBlockingFindings,
    latestFindings,
  } from './Reviews.svelte';
  import ScopeDecision from './ScopeDecision.svelte';
  import ScopeSummary from './ScopeSummary.svelte';
  import SpecDecision from './SpecDecision.svelte';
  import SpecSummary from './SpecSummary.svelte';
  import Tabs from './Tabs.svelte';
  import TaskList from './TaskList.svelte';
  import Track from './Track.svelte';
  import WorkSummary from './WorkSummary.svelte';
  import { agentTaskText } from './agents';
  import { knownFix } from './checkFix';
  import { parseDiff } from './diff';
  import { duration, relativeTime } from './format';
  import { clearAnswers, loadAnswers, saveAnswers } from './answers';
  import { isWorkPhase, runLine } from './phases';
  import {
    approvedScope,
    clearScopeDrafts,
    loadScopeSelection,
    saveScopeSelection,
    type ScopeSelection,
  } from './scope';
  import { effectiveEscalation } from './usage';
  import { choiceText } from './effort';
  import { isGitHubPushed } from './pullRequest';
  import { rolesText } from './skills';

  type Props = {
    runId: string;
    projectName?: string;
    onRunChanged?: () => void;
    onOpenProjectSettings?: () => void;
    onRunStarted?: (runId: string) => void;
  };

  type TabId =
    | 'resumen'
    | 'tareas'
    | 'cambios'
    | 'comprobaciones'
    | 'documentos'
    | 'revision'
    | 'registro';

  type BarNotice = {
    key: string;
    tone: 'error' | 'warning' | 'info';
    text: string;
    items?: string[];
    action?: { tab: TabId };
    role?: 'alert' | 'status';
  };

  let {
    runId,
    projectName,
    onRunChanged,
    onOpenProjectSettings,
    onRunStarted,
  }: Props = $props();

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
  let dismissing = $state(false);
  let submitting = $state(false);
  let discarding = $state(false);
  let confirmDiscard = $state(false);
  let discardError = $state<string | null>(null);
  let pushingFromDetails = $state(false);
  let pushInFlight = $state(false);
  let pushError = $state<string | null>(null);
  let pullRequestError = $state<string | null>(null);
  let correctionError = $state<string | null>(null);
  let refreshingPullRequest = $state(false);
  let pushRemotes = $state<Remote[]>([]);
  let pushTargetsLoaded = $state(false);
  let nowMs = $state(Date.now());
  let copyMessage = $state<string | null>(null);
  let copyError = $state<string | null>(null);
  let eventsEl = $state<HTMLDivElement | undefined>(undefined);
  let runViewEl = $state<HTMLElement | undefined>(undefined);
  let activeTab = $state<TabId>('resumen');
  let diffFocusPath = $state<string | null>(null);
  let scopeEdit = $state<(ScopeSelection & { key: string }) | null>(null);
  let answersEdit = $state<{
    runId: string;
    key: string;
    values: string[];
  } | null>(null);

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
  let lastPhaseKey: string | null = null;
  let lastPhase: Phase | null = null;
  let notifiedPhaseKey: string | null = null;
  let notifiedWorking: boolean | null = null;
  let pendingBarFocus = false;
  let pendingFromPhaseKey: string | null = null;
  let pendingFromWorking: boolean | null = null;
  // Subida terminada: se sigue mostrando hasta leer la ejecución ya marcada.
  let pushSettled = false;
  let pushTargetsRequestedFor: string | null = null;
  let pushTargetsRequestId = 0;
  let autoRefreshCheckedFor: string | null = null;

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

  function roleForPhase(
    phase: Phase,
  ): { role: keyof Models; label: string } | null {
    switch (phase.name) {
      case 'scoping':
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

  const commandsText = $derived(run ? deliveryCommands(run).join('\n') : '');

  const awaitingSpec = $derived(run?.phase.name === 'awaitingSpec');
  const awaitingResult = $derived(run?.phase.name === 'awaitingResult');
  const awaitingScope = $derived(run?.phase.name === 'awaitingScope');
  const scopeKey = $derived(
    run?.scoping ? `${run.id}:${run.scoping.revision}` : '',
  );
  const scopeSelection = $derived.by((): ScopeSelection | null => {
    if (!run?.scoping) return null;
    if (scopeEdit?.key === scopeKey) return scopeEdit;
    return loadScopeSelection(run.id, run.scoping);
  });
  const specQuestions = $derived(run?.change?.openQuestions ?? []);
  const specQuestionsKey = $derived(JSON.stringify(specQuestions));
  const specAnswers = $derived.by((): string[] => {
    if (!run) return [];
    if (answersEdit?.runId === run.id && answersEdit.key === specQuestionsKey) {
      return answersEdit.values;
    }
    return loadAnswers(run.id, specQuestions);
  });
  const documents = $derived.by(() => {
    const files = approval?.documents ?? [];
    const content = run ? approvedScope(run) : null;
    if (content === null) return files;
    const title = 'Alcance aprobado';
    return [{ path: title, title, content }, ...files];
  });
  const needsHelp = $derived(run?.phase.name === 'needsHelp');
  const delivered = $derived(run?.phase.name === 'delivered');
  const discarded = $derived(run?.phase.name === 'discarded');
  const workingNow = $derived(
    run !== null && isWorkPhase(run.phase) && working,
  );
  const pausedNow = $derived(
    run !== null && isWorkPhase(run.phase) && !working,
  );
  const stopped = $derived(pausedNow && lastError !== null);
  const canDiscard = $derived(
    run !== null &&
      run.phase.name !== 'delivered' &&
      run.phase.name !== 'discarded' &&
      !(isWorkPhase(run.phase) && working),
  );

  const effectivePhase = $derived.by((): Phase | null => {
    if (!run) return null;
    if (run.phase.name === 'needsHelp') {
      return run.help?.resumePhase ?? run.phase;
    }
    return run.phase;
  });

  const failedAttemptHelp = $derived.by(() => {
    if (!run || run.phase.name !== 'needsHelp') return false;
    const help = run.help;
    if (!help || help.tokenLimit === true) return false;
    const phase = help.resumePhase;
    if (phase.name !== 'implementing') return false;
    const task = run.change?.tasks[phase.task];
    return (
      task !== undefined &&
      typeof task.lastFailure === 'string' &&
      task.lastFailure === help.detail
    );
  });

  const fixableChecks = $derived.by(() => {
    if (!run || !failedAttemptHelp) return [];
    const detail = run.help?.detail ?? '';
    const lines = new Set(detail.split(/\r?\n/));
    const result: Array<{ name: string; fix: string }> = [];
    for (const check of run.project.checks) {
      if (!lines.has(`${check.name}:`)) continue;
      if (typeof check.fix === 'string' && check.fix.trim() !== '') continue;
      const fix = knownFix(check.command);
      if (fix === null) continue;
      result.push({ name: check.name, fix });
    }
    return result;
  });

  function afterSpec(phase: Phase | null): boolean {
    if (!phase) return false;
    switch (phase.name) {
      case 'implementing':
      case 'reviewingDiff':
      case 'awaitingResult':
      case 'delivering':
      case 'delivered':
        return true;
      default:
        return false;
    }
  }

  const usesResultChecks = $derived(
    afterSpec(effectivePhase) && run?.result !== null && run?.result !== undefined,
  );

  const checksInfo = $derived.by(() => {
    if (!run) {
      return { checks: [], source: 'baseline' as const };
    }
    if (usesResultChecks && run.result) {
      return { checks: run.result.checks ?? [], source: 'result' as const };
    }
    if (run.kind === 'project') {
      return { checks: [], source: 'baseline' as const };
    }
    return { checks: run.baseline ?? [], source: 'baseline' as const };
  });

  const checksPending = $derived(
    run?.kind !== 'project' &&
      run?.baselinePending === true &&
      checksInfo.source === 'baseline' &&
      checksInfo.checks.length === 0,
  );

  const checksWaiting = $derived(pausedNow || needsHelp);

  const reviewInfo = $derived.by((): {
    reviews: Review[];
    title: string;
    dismissTarget: 'spec' | 'diff' | null;
    outdated: boolean;
  } => {
    if (!run) {
      return {
        reviews: [],
        title: 'Revisión de la propuesta',
        dismissTarget: null,
        outdated: false,
      };
    }
    if (
      afterSpec(effectivePhase) &&
      (run.diffReviews?.length ?? 0) > 0
    ) {
      return {
        reviews: run.diffReviews,
        title: 'Revisión del resultado',
        dismissTarget: awaitingResult ? 'diff' : null,
        outdated: false,
      };
    }
    return {
      reviews: run.specReviews ?? [],
      title: 'Revisión de la propuesta',
      dismissTarget: awaitingSpec ? 'spec' : null,
      outdated: run.specUnreviewed === true,
    };
  });

  const changesCount = $derived.by(() => {
    if (!run) return 0;
    if (run.result) return run.result.files?.length ?? 0;
    if (approval?.patch) return parseDiff(approval.patch).files.length;
    return 0;
  });

  const visibleTabs = $derived.by((): { id: TabId; label: string }[] => {
    if (!run) return [];
    const tabs: { id: TabId; label: string }[] = [
      { id: 'resumen', label: 'Resumen' },
    ];
    const tasks = run.change?.tasks ?? [];
    if (tasks.length > 0) {
      tabs.push({ id: 'tareas', label: `Tareas (${tasks.length})` });
    }
    if (effectivePhase?.name === 'awaitingResult') {
      tabs.push({ id: 'cambios', label: `Cambios (${changesCount})` });
    }
    if (checksInfo.checks.length > 0 || checksPending) {
      tabs.push({
        id: 'comprobaciones',
        label:
          checksInfo.checks.length > 0
            ? `Comprobaciones (${checksInfo.checks.length})`
            : 'Comprobaciones',
      });
    }
    if (documents.length > 0) {
      tabs.push({ id: 'documentos', label: 'Documentos' });
    }
    if (reviewInfo.reviews.length > 0) {
      const count = latestFindings(reviewInfo.reviews, run.agents ?? []).length;
      tabs.push({ id: 'revision', label: `Revisión (${count})` });
    }
    tabs.push({ id: 'registro', label: 'Registro' });
    return tabs;
  });

  $effect(() => {
    if (!run) return;
    const ids = visibleTabs.map((tab) => tab.id);
    if (!ids.includes(activeTab)) {
      activeTab = 'resumen';
      diffFocusPath = null;
    }
  });

  const pageTitle = $derived.by(() => {
    if (!run) return 'Ejecución';
    const changeTitle = run.change?.title?.trim();
    if (changeTitle) return changeTitle;
    if (run.corrects) return `Corregir la pull request #${run.corrects.number}`;
    const firstLine = (run.request ?? '').split(/\r?\n/, 1)[0]?.trim();
    return firstLine || run.request || 'Ejecución';
  });

  const metaParts = $derived.by(() => {
    if (!run) return { prefix: '', branch: '', suffix: '' };
    const kind = run.corrects
      ? `Corrige la pull request #${run.corrects.number} de ${run.corrects.repo}`
      : run.kind === 'project'
        ? 'Proyecto nuevo'
        : run.kind === 'bug'
          ? 'Bug'
          : 'Cambio';
    const where = projectName?.trim() ? ` en ${projectName.trim()}` : '';
    const branch = (run.project?.baseBranch ?? '').trim();
    const when = relativeTime(run.createdAt, nowMs);
    return {
      prefix: `${kind}${where}${branch ? ' desde ' : ''}`,
      branch,
      suffix: when ? `, pedido ${when}` : '',
    };
  });

  const workingTitle = $derived.by(() => {
    if (!run) return '';
    const line = runLine({
      phase: run.phase,
      working: true,
      taskCount: run.change?.tasks.length ?? 0,
      stopped: false,
    });
    if (run.phase.name !== 'implementing' || run.phase.attempt <= 1) {
      return line;
    }
    if (run.phase.attempt === 2) return `${line}. Segundo intento`;
    return effectiveEscalation(run.models)
      ? `${line}. Con el modelo de refuerzo`
      : `${line}. Tercer intento`;
  });

  const workingNote = $derived.by((): string | undefined => {
    if (!run) return undefined;
    let elapsed: string | null = null;
    if (workingSince !== null) {
      const start = Date.parse(workingSince);
      if (!Number.isNaN(start)) {
        elapsed = duration(Math.max(0, nowMs - start));
      }
    }
    const role = roleForPhase(run.phase);
    let modelPart: string | null = null;
    if (role && run.models?.[role.role]) {
      const escalation =
        run.phase.name === 'implementing' && run.phase.attempt === 3
          ? effectiveEscalation(run.models)
          : null;
      const choice = escalation ?? run.models[role.role]!;
      const cli = CLI_NAMES[choice.cli] ?? choice.cli;
      // El proveedor que antepone OpenCode no ayuda a reconocer el modelo.
      modelPart = `${choiceText({
        ...choice,
        model: choice.model.split('/').pop() ?? choice.model,
      })} con ${cli}`;
    }
    if (modelPart && elapsed) return `${modelPart}, ${elapsed}`;
    return modelPart ?? elapsed ?? undefined;
  });

  const barNotices = $derived.by((): BarNotice[] => {
    const list: BarNotice[] = [];
    if (actionError) {
      list.push({
        key: 'action-error',
        tone: 'error',
        text: actionError,
        role: 'alert',
      });
    }
    if (!run) return list;

    const awaiting =
      run.phase.name === 'awaitingSpec' ||
      run.phase.name === 'awaitingResult';

    if (run.phase.name === 'needsHelp') {
      if (failedAttemptHelp) {
        list.push({
          key: 'keep-edits',
          tone: 'info',
          text: 'Se conserva lo hecho en esta tarea.',
          role: 'status',
        });
        fixableChecks.forEach((entry, index) => {
          list.push({
            key: `fix-help-${index}`,
            tone: 'info',
            text: `La app puede arreglar «${entry.name}» sin agente: añade «${entry.fix}» en Configuración, en esa comprobación, y pulsa Reintentar.`,
            role: 'status',
          });
        });
      }
    } else if (run.phase.name === 'awaitingScope') {
      if (staleNotice) {
        list.push({
          key: 'stale',
          tone: 'warning',
          text: staleNotice,
          role: 'status',
        });
      }
    } else if (awaiting) {
      if (staleNotice) {
        list.push({
          key: 'stale',
          tone: 'warning',
          text: staleNotice,
          role: 'status',
        });
      }
      if (approval !== null) {
        if (run.phase.name === 'awaitingSpec' && run.specUnreviewed) {
          list.push({
            key: 'unreviewed',
            tone: 'warning',
            text: 'Nadie ha revisado esta versión de la propuesta.',
            role: 'status',
          });
        }
        const blocking =
          run.phase.name === 'awaitingSpec'
            ? latestBlockingFindings(run.specReviews ?? [], run.agents ?? [])
            : latestBlockingFindings(run.diffReviews ?? [], run.agents ?? []);
        if (blocking.length > 0) {
          const outdated =
            run.phase.name === 'awaitingSpec' && run.specUnreviewed === true;
          const ending = outdated
            ? ' en la última revisión, que es de una versión anterior.'
            : ' en la última revisión.';
          list.push({
            key: 'blocking',
            tone: 'warning',
            text:
              blocking.length === 1
                ? `Hay 1 hallazgo bloqueante sin resolver${ending}`
                : `Hay ${blocking.length} hallazgos bloqueantes sin resolver${ending}`,
            items: blocking.map((finding) => finding.problem),
            action: { tab: 'revision' },
            role: 'status',
          });
        }

        if (run.phase.name === 'awaitingSpec') {
          const failingBaseline =
            run.kind === 'project'
              ? []
              : (run.baseline ?? []).filter((check) => !check.passed);
          if (failingBaseline.length > 0) {
            const names = failingBaseline
              .map((check) => check.name)
              .join(', ');
            list.push({
              key: 'baseline',
              tone: 'warning',
              text: failingBaseline.length === 1
                ? `La comprobación «${names}» ya fallaba antes de empezar: no detectará errores nuevos.`
                : `Estas comprobaciones ya fallaban antes de empezar y no detectarán errores nuevos: ${names}.`,
              action: { tab: 'comprobaciones' },
              role: 'status',
            });
          }

          const unverified = (run.change?.unverified ?? []).filter(
            (item) => typeof item === 'string' && item.trim() !== '',
          );
          if (unverified.length > 0) {
            list.push({
              key: 'unverified',
              tone: 'warning',
              text: unverified.length === 1
                ? 'La propuesta da por bueno 1 dato sin comprobar.'
                : `La propuesta da por buenos ${unverified.length} datos sin comprobar.`,
              items: unverified,
              action: activeTab === 'resumen' ? undefined : { tab: 'resumen' },
              role: 'status',
            });
          }
        }

        const reason = run.change?.noReproductionReason ?? '';
        if (
          run.phase.name === 'awaitingSpec' &&
          reason.trim() !== ''
        ) {
          list.push({
            key: 'no-reproduction',
            tone: 'warning',
            text: `No hay un test que demuestre el arreglo: ${reason}`,
            role: 'status',
          });
        }
        if (
          run.phase.name === 'awaitingResult' &&
          !run.reproduction &&
          reason.trim() !== ''
        ) {
          list.push({
            key: 'no-reproduction',
            tone: 'warning',
            text: `No hay un test que demuestre el arreglo: ${reason}`,
            role: 'status',
          });
        }

        if (
          run.phase.name === 'awaitingResult' &&
          run.result?.reproductionChanged
        ) {
          list.push({
            key: 'reproduction-changed',
            tone: 'warning',
            text: 'El test cambió después de reproducir el bug: esta salida ya no demuestra el arreglo.',
            role: 'status',
          });
        }

        if (run.phase.name === 'awaitingResult') {
          const modifiedTests = run.result?.modifiedTests ?? [];
          if (modifiedTests.length > 0) {
            list.push({
              key: 'modified-tests',
              tone: 'warning',
              text: 'Tests existentes modificados: revísalos antes de aprobar.',
              items: modifiedTests,
              action: { tab: 'cambios' },
              role: 'status',
            });
          }

          const binaryFiles = (run.result?.files ?? []).filter(
            (file) => file.binary,
          );
          if (binaryFiles.length > 0) {
            list.push({
              key: 'binary',
              tone: 'warning',
              text:
                binaryFiles.length === 1
                  ? 'Hay 1 archivo binario: su contenido no se puede mostrar.'
                  : `Hay ${binaryFiles.length} archivos binarios: su contenido no se puede mostrar.`,
              items: binaryFiles.map((file) => file.path),
              action: { tab: 'cambios' },
              role: 'status',
            });
          }

          if (
            run.kind !== 'project' &&
            (run.result?.checks?.length ?? 0) === 0
          ) {
            list.push({
              key: 'unverified',
              tone: 'warning',
              text: 'Este resultado no se ha verificado',
              role: 'status',
            });
          }
        }
      }
    } else if (pausedNow && lastError) {
      list.push({
        key: 'last-error',
        tone: 'warning',
        text: lastError,
        role: 'alert',
      });
    }

    return list;
  });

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

  function selectTab(id: string) {
    activeTab = id as TabId;
    diffFocusPath = null;
  }

  function openTab(id: TabId) {
    activeTab = id;
    diffFocusPath = null;
  }

  function openDiffAt(path: string) {
    diffFocusPath = path;
    activeTab = 'cambios';
  }

  function clearApproval() {
    approvalRequestId += 1;
    approval = null;
    approvalLoading = false;
    approvalError = null;
  }

  async function loadApproval(
    gen: number,
    id: string,
    keep = false,
  ) {
    const requestId = ++approvalRequestId;
    approvalLoading = true;
    approvalError = null;
    if (!keep) approval = null;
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
      notifyRunChanged(view.run, working);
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
      if (next.phase.name !== 'awaitingScope') staleNotice = null;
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

  async function loadPushTargets(id: string, gen: number) {
    const requestId = ++pushTargetsRequestId;
    try {
      const list = await pushTargets(id);
      if (
        destroyed ||
        gen !== generation ||
        requestId !== pushTargetsRequestId ||
        id !== currentRunId
      ) {
        return;
      }
      pushRemotes = Array.isArray(list) ? list : [];
      pushTargetsLoaded = true;
    } catch {
      if (
        destroyed ||
        gen !== generation ||
        requestId !== pushTargetsRequestId ||
        id !== currentRunId
      ) {
        return;
      }
      pushRemotes = [];
      pushTargetsLoaded = false;
    }
  }

  function reloadPushTargets(id: string, gen: number) {
    pushTargetsRequestedFor = id;
    void loadPushTargets(id, gen);
  }

  function maybeLoadPushTargets(next: Run, gen: number) {
    if (next.phase.name !== 'delivered' || next.pushed || next.corrects) return;
    if (pushTargetsRequestedFor === next.id) return;
    const id = next.id;
    pushTargetsRequestedFor = id;
    void loadPushTargets(id, gen);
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

  function notifyRunChanged(nextRun: Run, nextWorking: boolean) {
    const key = JSON.stringify(nextRun.phase);
    if (notifiedPhaseKey === null && notifiedWorking === null) {
      notifiedPhaseKey = key;
      notifiedWorking = nextWorking;
      return;
    }
    if (key !== notifiedPhaseKey || nextWorking !== notifiedWorking) {
      notifiedPhaseKey = key;
      notifiedWorking = nextWorking;
      onRunChanged?.();
    }
  }

  function focusIsInBar(): boolean {
    const active = document.activeElement;
    return active instanceof Element && active.closest('.decision-bar') !== null;
  }

  function captureDecisionFocus() {
    return {
      should: focusIsInBar() && run !== null,
      phaseKey: run ? JSON.stringify(run.phase) : null,
      working,
    };
  }

  function scheduleDecisionFocus(capture: {
    should: boolean;
    phaseKey: string | null;
    working: boolean;
  }) {
    if (!capture.should || capture.phaseKey === null) return;
    pendingBarFocus = true;
    pendingFromPhaseKey = capture.phaseKey;
    pendingFromWorking = capture.working;
  }

  function focusBarTitle() {
    runViewEl?.querySelector<HTMLElement>('.decision-title')?.focus();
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
    const previousPhase = lastPhase;
    const previousPhaseKey = lastPhaseKey;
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
        pushingFromDetails = details.pushing ?? false;
        if (pushSettled) {
          pushSettled = false;
          pushInFlight = false;
        }
        initialLoading = false;
        initialLoadError = null;
        nowMs = Date.now();
        syncClock();
        detailsOk = true;
        if (autoRefreshCheckedFor !== details.run.id) {
          autoRefreshCheckedFor = details.run.id;
          if (
            details.run.phase.name === 'delivered' &&
            isGitHubPushed(details.run.pushed) &&
            details.run.pullRequest?.state === 'open'
          ) {
            void autoRefreshPullRequest(details.run.id, gen);
          }
        }
        maybeLoadPushTargets(details.run, gen);
        const nextPhaseKey = JSON.stringify(details.run.phase);
        if (
          previousPhaseKey !== null &&
          previousPhaseKey !== nextPhaseKey
        ) {
          if (
            !(
              previousPhase &&
              isWorkPhase(previousPhase) &&
              isWorkPhase(details.run.phase)
            )
          ) {
            activeTab = 'resumen';
            diffFocusPath = null;
          }
        }
        lastPhaseKey = nextPhaseKey;
        lastPhase = details.run.phase;
        notifyRunChanged(details.run, details.working);
        syncApprovalForPhase(details.run, gen);
        if (
          pendingBarFocus &&
          pendingFromPhaseKey !== null &&
          (nextPhaseKey !== pendingFromPhaseKey ||
            details.working !== pendingFromWorking)
        ) {
          pendingBarFocus = false;
          void tick().then(() => {
            if (!destroyed) focusBarTitle();
          });
        }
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
        if (working || pushingFromDetails) {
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
    dismissing = false;
    submitting = false;
    discarding = false;
    confirmDiscard = false;
    discardError = null;
    pushingFromDetails = false;
    pushInFlight = false;
    pushSettled = false;
    pushError = null;
    pullRequestError = null;
    correctionError = null;
    refreshingPullRequest = false;
    autoRefreshCheckedFor = null;
    pushRemotes = [];
    pushTargetsLoaded = false;
    pushTargetsRequestedFor = null;
    pushTargetsRequestId += 1;
    nowMs = Date.now();
    copyMessage = null;
    copyError = null;
    activeTab = 'resumen';
    diffFocusPath = null;
    scopeEdit = null;
    answersEdit = null;
    lastPhaseKey = null;
    lastPhase = null;
    notifiedPhaseKey = null;
    notifiedWorking = null;
    pendingBarFocus = false;
    pendingFromPhaseKey = null;
    pendingFromWorking = null;
    eventsEl = undefined;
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
    const focusCapture = captureDecisionFocus();
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideRun(id, { kind: 'approve', tree });
      if (!destroyed && gen === generation && id === currentRunId) {
        clearApproval();
        scheduleDecisionFocus(focusCapture);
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
    skipReview = false,
  ): Promise<boolean> {
    if (submitting || !approval) return false;
    const trimmed = comment.trim();
    if (trimmed === '') return false;
    const gen = generation;
    const id = currentRunId;
    const tree = approval.tree;
    const focusCapture = captureDecisionFocus();
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideRun(id, {
        kind: 'requestChanges',
        tree,
        comment: trimmed,
        scope,
        ...(skipReview ? { skipReview: true } : {}),
      });
      if (!destroyed && gen === generation && id === currentRunId) {
        clearApproval();
        scheduleDecisionFocus(focusCapture);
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

  async function handleReview(): Promise<boolean> {
    if (submitting || !approval) return false;
    const gen = generation;
    const id = currentRunId;
    const tree = approval.tree;
    const focusCapture = captureDecisionFocus();
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideRun(id, { kind: 'review', tree });
      if (!destroyed && gen === generation && id === currentRunId) {
        clearApproval();
        scheduleDecisionFocus(focusCapture);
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

  function updateScope(selection: ScopeSelection) {
    if (!run?.scoping) return;
    scopeEdit = { ...selection, key: scopeKey };
    saveScopeSelection(run.id, run.scoping.revision, selection);
  }

  function updateAnswers(values: string[]) {
    if (!run) return;
    answersEdit = { runId: run.id, key: specQuestionsKey, values };
    saveAnswers(run.id, specQuestions, values);
  }

  function answersCleared(runId: string) {
    if (!run || run.id !== runId) return;
    clearAnswers(runId);
    answersEdit = {
      runId,
      key: specQuestionsKey,
      values: specQuestions.map(() => ''),
    };
  }

  async function handleScope(input: ScopeInput): Promise<boolean> {
    if (submitting || !run) return false;
    const gen = generation;
    const id = currentRunId;
    const focusCapture = captureDecisionFocus();
    submitting = true;
    actionError = null;
    staleNotice = null;
    try {
      await decideScope(id, input);
      clearScopeDrafts(id, input.revision);
      if (!destroyed && gen === generation && id === currentRunId) {
        scheduleDecisionFocus(focusCapture);
        requestCycle(gen, { followUp: true, invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        const appError = toAppError(error);
        if (appError.code === 'stale') {
          staleNotice =
            'El contenido ha cambiado desde que se mostró. Se ha cargado la versión actual; revísala y vuelve a decidir.';
          requestCycle(gen, { invalidateCycle: true });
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

  async function handleRetry(
    models: Models | null,
    agents: AgentOverride[] | null,
  ): Promise<boolean> {
    if (retrying || !run) return false;
    const gen = generation;
    const id = currentRunId;
    const focusCapture = captureDecisionFocus();
    retrying = true;
    actionError = null;
    actionFieldErrors = {};
    try {
      await retryRun(id, models, agents);
      if (!destroyed && gen === generation && id === currentRunId) {
        scheduleDecisionFocus(focusCapture);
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
    const focusCapture = captureDecisionFocus();
    revising = true;
    actionError = null;
    actionFieldErrors = {};
    try {
      await reviseRun(id, comment);
      if (!destroyed && gen === generation && id === currentRunId) {
        scheduleDecisionFocus(focusCapture);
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

  async function handleDismiss(
    target: 'spec' | 'diff',
    findings: FindingRef[],
    dismissed: boolean,
  ): Promise<void> {
    if (dismissing || !run) return;
    const phase = run.phase.name;
    if (phase !== 'awaitingSpec' && phase !== 'awaitingResult') return;
    if (phase === 'awaitingSpec' && target !== 'spec') return;
    if (phase === 'awaitingResult' && target !== 'diff') return;
    if (findings.length === 0) return;
    const gen = generation;
    const id = currentRunId;
    dismissing = true;
    actionError = null;
    try {
      await dismissFindings(id, target, findings, dismissed);
      if (!destroyed && gen === generation && id === currentRunId) {
        await loadApproval(gen, id, true);
        if (!destroyed && gen === generation && id === currentRunId) {
          requestCycle(gen, { followUp: true, invalidateCycle: true });
        }
      }
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        actionError = toAppError(error).message;
      }
      throw error;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        dismissing = false;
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

  async function handlePush(
    remote: string,
    separate = false,
  ): Promise<boolean> {
    if (pushInFlight || pushingFromDetails || !run) return false;
    const gen = generation;
    const id = currentRunId;
    pushInFlight = true;
    pushError = null;
    try {
      await pushRun(id, remote, separate);
      if (!destroyed && gen === generation && id === currentRunId) {
        pushSettled = true;
        requestCycle(gen, { invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pushError = toAppError(error).message;
        pushInFlight = false;
      }
      return false;
    }
  }

  async function handleCreateRepository(
    id: string,
    name: string,
  ): Promise<boolean> {
    if (pushInFlight || pushingFromDetails || !run || id !== currentRunId) {
      return false;
    }
    const gen = generation;
    pushInFlight = true;
    pushError = null;
    try {
      await createRepository(id, name);
      if (!destroyed && gen === generation && id === currentRunId) {
        pushSettled = true;
        reloadPushTargets(id, gen);
        requestCycle(gen, { invalidateCycle: true });
      }
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pushError = toAppError(error).message;
        pushInFlight = false;
        reloadPushTargets(id, gen);
      }
      return false;
    }
  }

  async function handleOpenPushed(target: PushedLinkTarget): Promise<void> {
    if (!run) return;
    const gen = generation;
    const id = currentRunId;
    pushError = null;
    try {
      await openPushed(id, target);
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pushError = toAppError(error).message;
      }
    }
  }

  async function handlePullRequestDraft(
    id: string,
  ): Promise<PullRequestDraft | null> {
    if (!run || id !== currentRunId) return null;
    const gen = generation;
    pullRequestError = null;
    try {
      const result = await pullRequestDraft(id);
      if (destroyed || gen !== generation || id !== currentRunId) return null;
      return result;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pullRequestError = toAppError(error).message;
      }
      return null;
    }
  }

  async function handleCreatePullRequest(
    id: string,
    title: string,
    body: string,
    draft: boolean,
  ): Promise<boolean> {
    if (!run || id !== currentRunId) return false;
    const gen = generation;
    pullRequestError = null;
    try {
      await createPullRequest(id, title, body, draft);
      if (destroyed || gen !== generation || id !== currentRunId) return false;
      requestCycle(gen, { followUp: true, invalidateCycle: true });
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pullRequestError = toAppError(error).message;
      }
      return false;
    }
  }

  async function handlePullRequestComments(
    id: string,
  ): Promise<PullComments | null> {
    if (!run || id !== currentRunId) return null;
    const gen = generation;
    correctionError = null;
    try {
      const result = await pullRequestComments(id);
      if (destroyed || gen !== generation || id !== currentRunId) return null;
      return result;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        correctionError = toAppError(error).message;
      }
      return null;
    }
  }

  async function handleStartCorrection(
    id: string,
    request: string,
  ): Promise<string | null> {
    if (!run || id !== currentRunId) return null;
    const gen = generation;
    correctionError = null;
    try {
      const newId = await startCorrection(id, request);
      if (destroyed || gen !== generation || id !== currentRunId) return null;
      onRunStarted?.(newId);
      return newId;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        correctionError = toAppError(error).message;
      }
      return null;
    }
  }

  async function handleRefreshPullRequest(id: string): Promise<boolean> {
    if (refreshingPullRequest || !run || id !== currentRunId) return false;
    const gen = generation;
    refreshingPullRequest = true;
    pullRequestError = null;
    try {
      await refreshPullRequest(id);
      if (destroyed || gen !== generation || id !== currentRunId) return false;
      requestCycle(gen, { followUp: true, invalidateCycle: true });
      return true;
    } catch (error) {
      if (!destroyed && gen === generation && id === currentRunId) {
        pullRequestError = toAppError(error).message;
      }
      return false;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        refreshingPullRequest = false;
      }
    }
  }

  async function autoRefreshPullRequest(id: string, gen: number) {
    refreshingPullRequest = true;
    try {
      await refreshPullRequest(id);
    } catch {
      return;
    } finally {
      if (!destroyed && gen === generation && id === currentRunId) {
        refreshingPullRequest = false;
      }
    }
    if (destroyed || gen !== generation || id !== currentRunId) return;
    requestCycle(gen, { followUp: true, invalidateCycle: true });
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
      copyMessage = 'Órdenes copiadas';
    } catch {
      copyError =
        'No se pudieron copiar las órdenes. Selecciona el texto y cópialo manualmente.';
    }
  }
</script>

{#snippet eventLog()}
  <div class="events">
    <h2>Sucesos</h2>
    {#if events.length === 0}
      <p class="muted">Sin sucesos.</p>
    {:else}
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
    {/if}
  </div>
{/snippet}

{#snippet barNoticesSnippet()}
  {#if barNotices.length > 0}
    <ul class="bar-notices">
      {#each barNotices as notice (notice.key)}
        <li
          class="bar-notice {notice.tone}"
          role={notice.role}
          data-notice={notice.key}
        >
          <div class="notice-body">
            <p>{notice.text}</p>
            {#if notice.items && notice.items.length > 0}
              <ul class="notice-items">
                {#each notice.items as item, index (index)}
                  <li>{item}</li>
                {/each}
              </ul>
            {/if}
          </div>
          {#if notice.action}
            <button
              type="button"
              class="notice-action"
              onclick={() => openTab(notice.action!.tab)}
            >
              Ver
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet approvalRetryActions()}
  {#if approvalError}
    <button type="button" onclick={retryApproval}>Reintentar</button>
  {/if}
{/snippet}

{#snippet workingActions()}
  <button
    type="button"
    onclick={() => void handlePause()}
    disabled={pausing}
    aria-describedby="pause-note"
  >
    {pausing ? 'Pausando…' : 'Pausar'}
  </button>
  <span id="pause-note" class="pause-note">
    Al continuar se repite el paso actual.
  </span>
{/snippet}

{#snippet pausedActions()}
  <button
    type="button"
    class="primary"
    onclick={() => void handleResume()}
    disabled={resuming}
  >
    Continuar
  </button>
{/snippet}

{#snippet pausedErrorActions()}
  <button
    type="button"
    class="turn"
    onclick={() => void handleResume()}
    disabled={resuming}
  >
    Continuar
  </button>
{/snippet}

{#snippet deliveredActions()}
  <button type="button" onclick={() => void copyCommands()}>
    {copyMessage ?? 'Copiar órdenes'}
  </button>
  <span class="visually-hidden" role="status">{copyMessage ?? ''}</span>
{/snippet}

{#snippet summaryPanel()}
  {#if run}
    {#if !delivered && (run.agents?.length ?? 0) > 0}
      <section class="run-skills" aria-labelledby="run-agents-title">
        <h2 id="run-agents-title">Agentes</h2>
        <ul class="run-skills-list">
          {#each run.agents ?? [] as agent (agent.id)}
            <li class="run-skill">
              <span class="run-skill-name">{agent.name}</span>
              <span class="run-skill-roles">{agentTaskText(agent)}</span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if !delivered && (run.skills?.length ?? 0) > 0}
      <section class="run-skills" aria-labelledby="run-skills-title">
        <h2 id="run-skills-title">Skills</h2>
        <ul class="run-skills-list">
          {#each run.skills ?? [] as skill (skill.id)}
            <li class="run-skill">
              <span class="run-skill-name">{skill.name}</span>
              {#if skill.roles.length === 0}
                <span class="run-skill-roles">solo para agentes</span>
              {:else}
                <span class="run-skill-roles">
                  para {rolesText(skill.roles)}
                </span>
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    {#if awaitingSpec || awaitingResult}
      {#if approval}
        {#if awaitingSpec}
          <SpecSummary
            run={approval.run}
            documents={approval.documents}
            specChanges={approval.specChanges}
            answers={specAnswers}
            disabled={submitting}
            onAnswersChange={updateAnswers}
          />
        {:else}
          <ResultSummary view={approval} onOpenFile={openDiffAt} />
        {/if}
      {/if}
    {:else if awaitingScope}
      {#if run.scoping && scopeSelection}
        <ScopeSummary
          proposal={run.scoping.proposal}
          selection={scopeSelection}
          disabled={submitting}
          onChange={updateScope}
        />
      {/if}
    {:else if needsHelp}
      <HelpSummary run={run} {onOpenProjectSettings} />
    {:else if delivered}
      <DeliveredSummary
        run={run}
        {commandsText}
        {copyError}
      />
    {:else if discarded}
      <div class="discarded-summary">
        <h2>Descartada</h2>
        <p class="request">{run.request}</p>
        <p>El trabajo no entregado se ha borrado. La ejecución está descartada.</p>
      </div>
    {:else}
      <WorkSummary
        run={run}
        {working}
        lastEvent={events.length > 0 ? events[events.length - 1] : null}
      />
    {/if}
  {/if}
{/snippet}

<section class="run-view" aria-labelledby="run-view-title" bind:this={runViewEl}>
  {#if initialLoading && !run}
    <div class="run-state">
      <h1 id="run-view-title">Ejecución</h1>
      <p class="notice" role="status">Cargando ejecución…</p>
    </div>
  {:else if initialLoadError && !run}
    <div class="run-state">
      <h1 id="run-view-title">Ejecución</h1>
      <div class="notice error" role="alert">
        <p>{initialLoadError}</p>
        <button type="button" onclick={retryInitialLoad}>Reintentar</button>
      </div>
    </div>
  {:else if run}
    <header class="run-header">
      <div class="title-row">
        <div class="title-block">
          <h1 id="run-view-title">{pageTitle}</h1>
          <p class="run-meta">{metaParts.prefix}{#if metaParts.branch}<code class="run-branch" title={metaParts.branch}>{metaParts.branch}</code>{/if}{metaParts.suffix}</p>
        </div>
        {#if canDiscard}
          <button
            type="button"
            class="discard-button"
            onclick={openDiscard}
            disabled={
              submitting ||
              dismissing ||
              discarding ||
              retrying ||
              revising ||
              pausing ||
              resuming
            }
          >
            Descartar
          </button>
        {/if}
      </div>
      <Track
        phase={run.phase}
        resumePhase={run.help?.resumePhase ?? null}
        {working}
        {stopped}
        depth={run.depth}
      />
    </header>

    <div class="run-tabs">
      <Tabs tabs={visibleTabs} active={activeTab} onSelect={selectTab} />
    </div>

    {#if (lastError && !pausedNow) || queryError}
      <div class="run-errors">
        {#if lastError && !pausedNow}
          <p class="notice error" role="alert">{lastError}</p>
        {/if}
        {#if queryError}
          <div class="notice error" role="alert">
            <p>{queryError}</p>
            <button type="button" onclick={manualRefresh}>Reintentar</button>
          </div>
        {/if}
      </div>
    {/if}

    <div class="run-body">
      <div
        class="run-panel"
        role="tabpanel"
        id={`panel-${activeTab}`}
        aria-labelledby={`tab-${activeTab}`}
      >
        {#if activeTab === 'resumen'}
          {@render summaryPanel()}
        {:else if activeTab === 'tareas'}
          {#if run.change && run.change.tasks.length > 0}
            <TaskList
              tasks={run.change.tasks}
              phase={run.phase}
              resumePhase={run.help?.resumePhase ?? null}
              {working}
              agents={run.agents ?? []}
            />
          {/if}
        {:else if activeTab === 'cambios'}
          {#if approval?.patch === null || approval === null}
            <p class="hint">No hay diff disponible.</p>
          {:else}
            <DiffView patch={approval.patch} openPath={diffFocusPath} />
          {/if}
        {:else if activeTab === 'comprobaciones'}
          <ChecksList
            checks={checksInfo.checks}
            source={checksInfo.source}
            pending={checksPending}
            waiting={checksWaiting}
            {onOpenProjectSettings}
          />
        {:else if activeTab === 'documentos'}
          <Documents {documents} />
        {:else if activeTab === 'revision'}
          <Reviews
            reviews={reviewInfo.reviews}
            title={reviewInfo.title}
            agents={run.agents ?? []}
            outdated={reviewInfo.outdated}
            onDismiss={reviewInfo.dismissTarget
              ? (findings, dismissed) =>
                  handleDismiss(
                    reviewInfo.dismissTarget!,
                    findings,
                    dismissed,
                  )
              : undefined}
          />
        {:else if activeTab === 'registro'}
          <section class="log-panel">
            <h2>Petición</h2>
            <p class="request full-request">{run.request}</p>
            {@render eventLog()}
          </section>
        {/if}
      </div>
    </div>

    {#if awaitingSpec || awaitingResult}
      {#if approval === null}
        <DecisionBar
          title={approvalError ??
            (awaitingSpec ? 'Cargando propuesta…' : 'Cargando resultado…')}
          tone="idle"
          noticeCount={barNotices.length}
          notices={barNoticesSnippet}
          actions={approvalRetryActions}
        />
      {:else if awaitingSpec}
        <SpecDecision
          view={approval}
          answers={specAnswers}
          busy={submitting || dismissing}
          notices={barNoticesSnippet}
          noticeCount={barNotices.length}
          onApprove={handleApprove}
          onRequestChanges={(comment, skipReview) =>
            handleRequestChanges('spec', comment, skipReview)}
          onReview={handleReview}
          onAnswersCleared={answersCleared}
          onDismiss={(findings, dismissed) =>
            handleDismiss('spec', findings, dismissed)}
        />
      {:else}
        <ResultDecision
          view={approval}
          busy={submitting || dismissing}
          notices={barNoticesSnippet}
          noticeCount={barNotices.length}
          onApprove={handleApprove}
          onRequestChanges={handleRequestChanges}
          onDismiss={(findings, dismissed) =>
            handleDismiss('diff', findings, dismissed)}
        />
      {/if}
    {:else if awaitingScope}
      {#if run.scoping && scopeSelection}
        {#key scopeKey}
          <ScopeDecision
            runId={run.id}
            scoping={run.scoping}
            selection={scopeSelection}
            busy={submitting}
            notices={barNoticesSnippet}
            noticeCount={barNotices.length}
            onDecide={handleScope}
          />
        {/key}
      {/if}
    {:else if needsHelp}
      <HelpDecision
        run={run}
        busy={retrying || revising}
        fieldErrors={actionFieldErrors}
        notices={barNoticesSnippet}
        noticeCount={barNotices.length}
        onRetry={handleRetry}
        onRevise={handleRevise}
      />
    {:else if delivered}
      <DeliveredDecision
        {run}
        targets={pushRemotes}
        targetsLoaded={pushTargetsLoaded}
        pushing={pushInFlight || pushingFromDetails}
        error={pushError}
        pullRequestError={pullRequestError}
        correctionError={correctionError}
        refreshingPullRequest={refreshingPullRequest}
        noticeCount={barNotices.length}
        notices={barNoticesSnippet}
        copyActions={deliveredActions}
        onPush={handlePush}
        onCreateRepository={handleCreateRepository}
        onOpen={handleOpenPushed}
        onPullRequestDraft={handlePullRequestDraft}
        onCreatePullRequest={handleCreatePullRequest}
        onRefreshPullRequest={handleRefreshPullRequest}
        onPullRequestComments={handlePullRequestComments}
        onStartCorrection={handleStartCorrection}
      />
    {:else if discarded}
      <!-- Sin barra tras descartar. -->
    {:else if workingNow}
      <DecisionBar
        title={workingTitle}
        note={workingNote}
        tone="work"
        noticeCount={barNotices.length}
        notices={barNoticesSnippet}
        actions={workingActions}
      />
    {:else if pausedNow}
      {#if lastError}
        <DecisionBar
          title="Se detuvo por un error"
          tone="turn"
          noticeCount={barNotices.length}
          notices={barNoticesSnippet}
          actions={pausedErrorActions}
        />
      {:else}
        <DecisionBar
          title="En pausa"
          note="Se conserva el trabajo terminado."
          tone="idle"
          noticeCount={barNotices.length}
          notices={barNoticesSnippet}
          actions={pausedActions}
        />
      {/if}
    {/if}
  {:else}
    <div class="run-state">
      <h1 id="run-view-title">Ejecución</h1>
      <p class="notice" role="status">No hay datos de la ejecución.</p>
    </div>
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
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--lienzo);
    color: var(--tinta);
  }

  .run-state {
    flex: 1 1 auto;
    min-height: 0;
    padding: 18px 24px;
    position: relative;
    overflow-y: auto;
  }

  .run-header {
    flex: none;
    min-width: 0;
    padding: 18px 24px 0;
  }

  .title-row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
  }

  .title-block {
    flex: 1;
    min-width: 0;
  }

  h1 {
    display: -webkit-box;
    margin: 0 0 3px;
    overflow: hidden;
    font-size: 21px;
    font-weight: 650;
    line-height: 1.25;
    letter-spacing: -0.018em;
    text-wrap: balance;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .run-meta {
    margin: 0;
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .run-branch {
    display: inline-block;
    max-width: min(16rem, 100%);
    overflow: hidden;
    padding: 0 2px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--tinta) 7%, transparent);
    color: var(--tinta);
    font: 12px/1.4 ui-monospace, SFMono-Regular, Menlo, monospace;
    text-overflow: ellipsis;
    white-space: nowrap;
    vertical-align: bottom;
  }

  .discard-button {
    flex: none;
  }

  .run-tabs {
    flex: none;
    min-width: 0;
    padding: 0 24px;
  }

  .run-errors {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px 24px 0;
  }

  .run-errors .notice {
    margin: 0;
  }

  .run-body {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 40px;
    min-width: 0;
    position: relative;
    overflow-y: auto;
    padding: 18px 24px 24px;
  }

  .run-panel {
    min-width: 0;
  }

  .run-skills {
    min-width: 0;
    max-width: 72ch;
    margin-bottom: 16px;
  }

  .run-skills-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .run-skill {
    display: flex;
    flex-wrap: wrap;
    gap: 0 6px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .run-skill-name {
    font-weight: 600;
  }

  .run-skill-roles {
    color: var(--tenue);
  }

  h2 {
    margin: 0 0 4px;
    color: var(--tinta);
    font: 600 14px/1.4 -apple-system, system-ui, sans-serif;
    letter-spacing: normal;
  }

  .request {
    margin: 0 0 12px;
    max-width: 62ch;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .full-request {
    font: 15.5px/1.6 ui-serif, 'New York', Georgia, serif;
  }

  .discarded-summary {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .discarded-summary p {
    margin: 0;
  }

  .log-panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .log-panel .request {
    margin: 0;
  }

  .events {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .events-scroll {
    max-height: 22rem;
    position: relative;
    overflow-y: auto;
    border-top: 1px solid var(--linea);
  }

  .event-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 8px 0;
    list-style: none;
  }

  .event {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .event-kind {
    font-weight: 600;
  }

  .event.warning .event-kind {
    color: var(--ojo);
  }

  .event.error .event-kind {
    color: var(--ojo);
  }

  .event-message {
    min-width: 0;
    white-space: pre-wrap;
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

  .notice-action {
    flex: none;
  }

  .pause-note {
    color: var(--tenue);
    font-size: 12.5px;
  }

  @media (max-width: 759.98px) {
    .run-header {
      padding: 14px 16px 0;
    }

    .run-tabs,
    .run-errors {
      padding-right: 16px;
      padding-left: 16px;
    }

    .run-body {
      padding: 14px 16px 18px;
    }

    .run-state {
      padding: 14px 16px;
    }
  }

  /* Ventana baja: la decisión y su contenido ganan sitio a la cabecera. */
  @media (max-height: 600px) {
    .run-header {
      padding-top: 6px;
    }

    h1 {
      font-size: 17px;
      -webkit-line-clamp: 1;
      line-clamp: 1;
    }

    .run-header :global(.track) {
      margin-top: 10px;
    }

    .run-tabs :global(.tabs) {
      margin-top: 4px;
    }

    .run-body {
      padding-top: 10px;
    }
  }
</style>
