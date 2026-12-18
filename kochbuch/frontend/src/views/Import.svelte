<script>
  import Icon from '../components/Icon.svelte';
  import { postForm } from '../lib/api.js';
  import { recipeHash } from '../lib/routes.js';
  import TopBar from '../components/TopBar.svelte';

  let files = $state([]);
  let overwrite = $state(false);
  let busy = $state(false);
  let error = $state('');
  let results = $state(null);
  let input = $state();

  const LABELS = {
    importiert: 'importiert',
    'unverändert': 'schon vorhanden',
    'übersprungen': 'nicht überschrieben',
    'überschrieben': 'überschrieben',
    foto: 'Foto',
    fehler: 'Fehler',
  };

  const counts = $derived(
    results ? results.reduce((acc, r) => ({ ...acc, [r.status]: (acc[r.status] || 0) + 1 }), {}) : {},
  );

  function pick(e) {
    files = [...e.currentTarget.files];
    results = null;
    error = '';
  }

  async function run() {
    busy = true;
    error = '';
    try {
      const form = new FormData();
      for (const f of files) form.append('files', f, f.name);
      results = (await postForm(`api/import?overwrite=${overwrite}`, form)).results;
      files = [];
      input.value = '';
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
</script>

<TopBar title="Rezepte importieren" back="#/" />

<div class="page">
  <section class="card">
    <p>Wähle eine oder mehrere <b>Cooklang-Dateien</b> (<code>.cook</code>) aus. Bilder mit dem gleichen Namen wie ein Rezept (z.&nbsp;B. <code>Käsekuchen.jpg</code> zu <code>Käsekuchen.cook</code>) werden als Rezeptfoto übernommen.</p>
    <p class="muted small">Auf dem iPhone öffnet sich die Dateien-App: dort „Auswählen“ tippen, um mehrere Dateien zu markieren.</p>

    <input bind:this={input} type="file" multiple onchange={pick} hidden />
    <button onclick={() => input.click()} disabled={busy}>Dateien auswählen …</button>
    {#if files.length}
      <p><b>{files.length}</b> {files.length === 1 ? 'Datei' : 'Dateien'} ausgewählt</p>
    {/if}

    <label class="check">
      <input type="checkbox" bind:checked={overwrite} />
      <span>Vorhandene Rezepte mit gleichem Titel überschreiben<br /><span class="muted small">Die alte Fassung wird vorher in den Papierkorb gelegt.</span></span>
    </label>

    <button class="primary wide" onclick={run} disabled={busy || !files.length}>
      {busy ? 'Importiere …' : 'Importieren'}
    </button>
    {#if error}<p class="error">{error}</p>{/if}
  </section>

  {#if results}
    <section class="card result">
      <h2>Ergebnis</h2>
      <p class="summary">
        {#each Object.entries(counts) as [status, n]}<span class="pill st-{status}">{n} {LABELS[status] ?? status}</span>{/each}
      </p>
      <ul>
        {#each results as r}
          <li class="st-{r.status}">
            <span class="state">{#if ['importiert', 'überschrieben', 'foto'].includes(r.status)}<Icon name="check" /> {:else if r.status === 'fehler'}<Icon name="x" /> {/if}{LABELS[r.status] ?? r.status}</span>
            <span class="name">
              {#if r.slug && r.status !== 'fehler'}<a href={recipeHash(r.slug)}>{r.file}</a>{:else}{r.file}{/if}
              {#if r.message}<br /><span class="muted small">{r.message}</span>{/if}
            </span>
          </li>
        {/each}
      </ul>
      <a class="btn primary" href="#/">Zur Übersicht</a>
    </section>
  {/if}
</div>

<style>
  .small { font-size: 0.85rem; }
  code { font-size: 0.9em; }
  .check { display: flex; gap: 12px; align-items: flex-start; margin: 16px 0; cursor: pointer; }
  .check input { width: 22px; height: 22px; min-height: 22px; flex: none; margin-top: 2px; accent-color: var(--accent); }
  .wide { width: 100%; }
  .result { margin-top: 16px; }
  h2 { margin-top: 0; }
  .summary { display: flex; flex-wrap: wrap; gap: 6px; }
  .pill { font-size: 0.85rem; padding: 2px 10px; border-radius: 999px; background: var(--card-2); }
  ul { list-style: none; padding: 0; margin: 0 0 16px; }
  li { display: grid; grid-template-columns: 11rem 1fr; gap: 8px; padding: 8px 0; border-bottom: 1px solid var(--line); font-size: 0.95rem; }
  @media (max-width: 480px) { li { grid-template-columns: 1fr; gap: 0; } }
  .state { font-weight: 600; white-space: nowrap; }
  .st-importiert .state, .st-überschrieben .state, .st-foto .state { color: var(--ok); }
  .st-fehler .state { color: var(--bad); }
  .st-übersprungen .state { color: var(--accent); }
  .name { overflow-wrap: anywhere; }
</style>
