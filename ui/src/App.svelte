<script lang="ts">
  import AgentPanel from './lib/AgentPanel.svelte';
</script>

<main>
  <h1>Harness OpenSpec</h1>
  <AgentPanel />
</main>

<style>
  :global(*) {
    box-sizing: border-box;
  }

  :global(body) {
    margin: 0;
    background: var(--bg, #f4f4f2);
    color: var(--text, #1b1b1b);
    font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
    line-height: 1.5;
  }

  @media (prefers-color-scheme: dark) {
    :global(body) {
      background: var(--bg, #121212);
      color: var(--text, #f0f0f0);
    }
  }

  main {
    max-width: 760px;
    margin: 0 auto;
    padding: clamp(1rem, 4vw, 2.5rem);
  }

  h1 {
    margin: 0 0 1.25rem;
    font-size: clamp(1.5rem, 4vw, 2rem);
  }
</style>
