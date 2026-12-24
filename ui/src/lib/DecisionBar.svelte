<script lang="ts">
  import type { Snippet } from 'svelte';

  type Tone = 'turn' | 'work' | 'done' | 'idle';

  type Props = {
    title: string;
    note?: string;
    tone: Tone;
    noticeCount?: number;
    notices?: Snippet;
    form?: Snippet;
    actions: Snippet;
  };

  let {
    title,
    note,
    tone,
    noticeCount = 0,
    notices,
    form,
    actions,
  }: Props = $props();

  let titleElement = $state<HTMLElement | undefined>(undefined);

  export function focusTitle() {
    titleElement?.focus();
  }
</script>

<footer class="decision-bar tone-{tone}">
  {#if notices || form}
    <div class="decision-scroll" class:has-more={noticeCount > 1}>
      {#if notices}
        {@render notices()}
      {/if}
      {#if form}
        {@render form()}
      {/if}
    </div>
  {/if}
  <div class="decision-head">
    <div class="decision-heading">
      <strong
        class="decision-title"
        role="status"
        tabindex="-1"
        bind:this={titleElement}
      >
        {title}
      </strong>
      {#if note}
        <span class="decision-note">{note}</span>
      {/if}
    </div>
    <div class="decision-actions">
      {#if noticeCount > 1}
        <span class="decision-notice-count">
          {noticeCount} avisos antes de decidir
        </span>
      {/if}
      {@render actions()}
    </div>
  </div>
</footer>

<style>
  .decision-bar {
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    min-height: 0;
    max-height: 55vh;
    max-height: 55dvh;
    border-top: 1px solid var(--linea);
    background: var(--hoja);
  }

  .decision-head {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 13px 24px;
  }

  .decision-heading {
    flex: 1;
    min-width: 140px;
  }

  .decision-title {
    display: block;
    font-weight: 650;
  }

  .decision-title:focus-visible {
    outline: 2px solid var(--tinta);
    outline-offset: 2px;
  }

  .tone-turn .decision-title {
    color: var(--turno);
  }

  .tone-work .decision-title {
    color: var(--maq);
  }

  .tone-done .decision-title {
    color: var(--bien);
  }

  .tone-idle .decision-title {
    color: var(--tenue);
  }

  .decision-note {
    display: block;
    color: var(--tenue);
    font-size: 12.5px;
  }

  .decision-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .decision-notice-count {
    color: var(--tenue);
    font-size: 12.5px;
  }

  .decision-scroll {
    flex: 1 1 auto;
    min-height: 0;
    padding: 12px 24px 0;
    position: relative;
    overflow-y: auto;
  }

  @media (max-height: 600px) {
    .decision-head {
      padding-top: 9px;
      padding-bottom: 9px;
    }
  }

  .decision-scroll.has-more {
    border-bottom: 1px solid var(--linea);
  }
</style>
