<script>
  import { getJson } from './api.js';

  let health = $state(null);
  let error = $state('');
  let loading = $state(false);

  async function load() {
    loading = true;
    error = '';
    try {
      health = await getJson('api/health');
    } catch (e) {
      error = String(e.message ?? e);
    } finally {
      loading = false;
    }
  }

  load();
</script>

<main>
  <div class="hero">
    <div class="icon" aria-hidden="true">👨‍🍳</div>
    <h1>Kochbuch läuft</h1>
    {#if health}<p class="muted">Version {health.version}</p>{/if}
  </div>

  <section class="card">
    <h2>Systemcheck</h2>
    {#if loading && !health}
      <p class="muted">Prüfe …</p>
    {:else if error}
      <p class="bad">Backend nicht erreichbar: {error}</p>
    {:else if health}
      <ul>
        <li class:ok={true}>Backend antwortet</li>
        <li class:ok={health.data_dir_writable} class:bad={!health.data_dir_writable}>
          Datenordner {health.data_dir_writable ? 'beschreibbar' : 'nicht beschreibbar'}
        </li>
        <li class:ok={health.homeassistant.connected} class:bad={!health.homeassistant.connected}>
          Home Assistant: {health.homeassistant.detail}
        </li>
        <li class:ok={health.homeassistant.ai_task_entities.length > 0}
            class:bad={health.homeassistant.ai_task_entities.length === 0}>
          KI-Task: {health.homeassistant.ai_task_entities.join(', ') || 'keine gefunden'}
        </li>
      </ul>
    {/if}
    <button onclick={load} disabled={loading}>Erneut prüfen</button>
  </section>
</main>

<style>
  main { max-width: 640px; margin: 0 auto; padding: 24px 16px 48px; }
  .hero { text-align: center; margin: 32px 0; }
  .icon { font-size: 72px; }
  h1 { margin: 8px 0 4px; font-size: 2rem; }
  h2 { margin-top: 0; font-size: 1.2rem; }
  .card { background: var(--card); border-radius: var(--radius); padding: 20px; box-shadow: 0 1px 3px rgb(0 0 0 / 0.08); }
  ul { list-style: none; padding: 0; margin: 0 0 20px; }
  li { padding: 10px 0 10px 32px; position: relative; border-bottom: 1px solid color-mix(in srgb, var(--muted) 20%, transparent); }
  li::before { content: '•'; position: absolute; left: 8px; color: var(--muted); }
  li.ok::before { content: '✓'; color: var(--ok); font-weight: 700; }
  li.bad::before { content: '✗'; color: var(--bad); font-weight: 700; }
  .muted { color: var(--muted); margin: 0; }
  .bad { color: var(--bad); }
</style>
