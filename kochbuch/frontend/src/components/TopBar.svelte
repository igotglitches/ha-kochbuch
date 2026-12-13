<script>
  let { title = '', back = null, hideInHA = false, children } = $props();
</script>

<header class:hide-in-ha={hideInHA}>
  {#if back}
    <a class="back" href={back} aria-label="Zurück">
      <svg width="12" height="20" viewBox="0 0 12 20" aria-hidden="true">
        <path d="M10 2 2 10l8 8" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </a>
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
  /* inside Home Assistant (iframe): HA shows its own title bar above us; the safe area is
     already HA's, and on the start page our "Kochbuch" title would just repeat HA's (#12) */
  :global(html.in-ha) header { padding-top: 6px; padding-bottom: 6px; }
  :global(html.in-ha) header.hide-in-ha { display: none; }
  .bar-title { flex: 1; margin: 0; font-size: 1.15rem; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .back {
    width: 44px; height: 44px; display: grid; place-items: center;
    color: var(--accent);
  }
  .slot { display: flex; gap: 8px; }
</style>
