<script lang="ts">
  import type { RunSummary } from './api';
  import { runGroup } from './phases';

  type Props = Pick<
    RunSummary,
    'phase' | 'working' | 'taskCount' | 'stopped'
  >;

  let { phase, working, taskCount, stopped }: Props = $props();

  const kind = $derived.by(() => {
    if (phase.name === 'delivered') return 'delivered';
    if (phase.name === 'discarded') return 'discarded';
    const group = runGroup({ phase, working, taskCount, stopped });
    if (group === 'Te esperan') return 'waiting';
    if (group === 'En marcha') return 'working';
    return 'paused';
  });
</script>

<span class="run-dot {kind}" data-state={kind} aria-hidden="true"></span>

<style>
  .run-dot {
    position: relative;
    display: inline-block;
    flex: none;
    width: 8px;
    height: 8px;
  }

  .waiting {
    background: var(--turno);
    border-radius: 2px;
    transform: rotate(45deg);
  }

  .working {
    background: var(--maq);
    border-radius: 50%;
  }

  .paused::before,
  .paused::after {
    content: '';
    position: absolute;
    top: 0;
    width: 2px;
    height: 8px;
    border-radius: 1px;
    background: var(--tenue);
  }

  .paused::before {
    left: 1px;
  }

  .paused::after {
    right: 1px;
  }

  .delivered::before {
    content: '';
    position: absolute;
    left: 2px;
    top: 0;
    width: 3px;
    height: 5px;
    border-right: 2px solid var(--bien);
    border-bottom: 2px solid var(--bien);
    transform: rotate(45deg);
  }

  .discarded::before,
  .discarded::after {
    content: '';
    position: absolute;
    left: 3px;
    top: 0;
    width: 2px;
    height: 8px;
    background: var(--tenue);
    transform: rotate(45deg);
  }

  .discarded::after {
    transform: rotate(-45deg);
  }
</style>
