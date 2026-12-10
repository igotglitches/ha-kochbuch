<script>
  import { getJson, sendJson } from '../lib/api.js';
  import TopBar from '../components/TopBar.svelte';

  let health = $state(null);
  let error = $state('');
  let loading = $state(false);

  async function load() {
    loading = true;
    error = '';
    try {
      health = await getJson('api/health');
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }
  let ai = $state(null);
  let aiSaved = $state(false);
  getJson('api/capture/status').then((s) => (ai = s)).catch(() => {});

  async function setAi(e) {
    aiSaved = false;
    try {
      ai.entity = (await sendJson('PUT', 'api/settings/ai', { entity_id: e.currentTarget.value || null })).entity;
      aiSaved = true;
    } catch (err) {
      error = err.message;
    }
  }

  load();
</script>

<TopBar title="Systeminfo" back="#/" />

<div class="page">
  <section class="card">
    <h2>Systemcheck</h2>
    {#if loading && !health}
      <p class="muted">Prüfe …</p>
    {:else if error}
      <p class="error">Backend nicht erreichbar: {error}</p>
    {:else if health}
      <p class="muted">Kochbuch Version {health.version}</p>
      <ul>
        <li class="ok">Backend antwortet</li>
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

  {#if ai?.entities?.length}
    <section class="card">
      <h2>KI fürs Erfassen</h2>
      <label class="field">
        <span>Welche KI liest Links, Texte und Fotos?</span>
        <select value={ai.entity ?? ''} onchange={setAi}>
          <option value="">Standard von Home Assistant</option>
          {#each ai.entities as e}<option value={e}>{e}</option>{/each}
        </select>
      </label>
      {#if aiSaved}<p class="muted">Gespeichert.</p>{/if}
    </section>
  {/if}
</div>

<style>
  h2 { margin-top: 0; }
  section + section { margin-top: 14px; }
  ul { list-style: none; padding: 0; margin: 0 0 20px; }
  li { padding: 10px 0 10px 32px; position: relative; border-bottom: 1px solid var(--line); }
  li::before { content: '•'; position: absolute; left: 8px; color: var(--muted); }
  li.ok::before { content: '✓'; color: var(--ok); font-weight: 700; }
  li.bad::before { content: '✗'; color: var(--bad); font-weight: 700; }
</style>
