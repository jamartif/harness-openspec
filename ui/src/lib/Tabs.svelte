<script lang="ts">
  type Tab = { id: string; label: string };

  type Props = {
    tabs: Tab[];
    active: string;
    onSelect: (id: string) => void;
  };

  let { tabs, active, onSelect }: Props = $props();

  let tablist = $state<HTMLDivElement | undefined>(undefined);

  const focusableId = $derived(
    tabs.some((tab) => tab.id === active) ? active : tabs[0]?.id,
  );

  function moveTo(index: number) {
    const tab = tabs[index];
    if (!tab) return;
    onSelect(tab.id);
    const buttons =
      tablist?.querySelectorAll<HTMLButtonElement>('[role="tab"]');
    buttons?.[index]?.focus();
  }

  function handleKeydown(event: KeyboardEvent, index: number) {
    if (tabs.length === 0) return;
    let next: number | null = null;
    switch (event.key) {
      case 'ArrowRight':
        next = (index + 1) % tabs.length;
        break;
      case 'ArrowLeft':
        next = (index - 1 + tabs.length) % tabs.length;
        break;
      case 'Home':
        next = 0;
        break;
      case 'End':
        next = tabs.length - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    moveTo(next);
  }
</script>

<div
  class="tabs"
  role="tablist"
  aria-label="Pestañas"
  bind:this={tablist}
>
  {#each tabs as tab, index (tab.id)}
    <button
      type="button"
      role="tab"
      id={`tab-${tab.id}`}
      aria-controls={`panel-${tab.id}`}
      aria-selected={tab.id === active}
      tabindex={tab.id === focusableId ? 0 : -1}
      class:active={tab.id === active}
      onclick={() => onSelect(tab.id)}
      onkeydown={(event) => handleKeydown(event, index)}
    >
      {tab.label}
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    gap: 20px;
    margin-top: 16px;
    padding: 2px 2px 0;
    border-bottom: 1px solid var(--linea);
    overflow-x: auto;
    overflow-y: hidden;
    font-size: 13px;
  }

  .tabs button {
    flex: none;
    min-height: 32px;
    margin-bottom: -1px;
    padding: 7px 0 6px;
    border: 0;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--tenue);
    font: inherit;
    font-size: 13px;
    font-weight: 400;
    white-space: nowrap;
  }

  .tabs button:hover:not(:disabled) {
    filter: none;
    color: var(--tinta);
  }

  .tabs button.active {
    color: var(--tinta);
    font-weight: 600;
    border-bottom-color: var(--tinta);
  }

  .tabs button:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: -2px;
  }
</style>
