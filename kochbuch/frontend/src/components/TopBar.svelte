<script>
  let { title = '', back = null, children } = $props();
</script>

<header>
  {#if back}
    <a class="back" href={back} aria-label="Zurück">‹</a>
  {/if}
  <div class="bar-title">{title}</div>
  <div class="slot">{@render children?.()}</div>
</header>

<style>
  header {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: calc(8px + env(safe-area-inset-top)) 12px 8px;
    background: color-mix(in srgb, var(--bg) 88%, transparent);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border-bottom: 1px solid var(--line);
  }
  .bar-title { flex: 1; margin: 0; font-size: 1.15rem; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .back {
    width: 44px; height: 44px; display: grid; place-items: center;
    font-size: 2rem; line-height: 1; text-decoration: none; color: var(--accent);
  }
  .slot { display: flex; gap: 8px; }
</style>
