<script>
  import { getJson, postForm, sendJson } from '../lib/api.js';
  import { navigate } from '../lib/router.svelte.js';
  import TopBar from '../components/TopBar.svelte';

  const MODES = { link: 'Link', text: 'Text', photo: 'Foto' };
  let mode = $state(MODES[localStorage.getItem('capture-mode')] ? localStorage.getItem('capture-mode') : 'link');
  let status = $state(null);
  let url = $state('');
  let text = $state('');
  let photos = $state([]);
  let previews = $state([]);
  let busy = $state(false);
  let error = $state('');
  let step = $state('');
  let failedJob = $state(null);
  let lastAction = $state(null);
  let fileInput = $state();

  $effect(() => localStorage.setItem('capture-mode', mode));

  getJson('api/capture/status')
    .then((s) => (status = s))
    .catch(() => (status = { available: false, detail: 'Status unbekannt' }));

  function choose(e) {
    const files = [...(e.currentTarget.files ?? [])].slice(0, 4);
    for (const p of previews) URL.revokeObjectURL(p);
    photos = files;
    previews = files.map((f) => URL.createObjectURL(f));
  }

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  // Capturing runs as a job in the add-on (the AI may need minutes when overloaded); poll it.
  async function follow(jobId) {
    busy = true;
    error = '';
    failedJob = null;
    sessionStorage.setItem('capture-job', jobId);
    try {
      for (;;) {
        const job = await getJson(`api/capture/jobs/${jobId}`);
        step = job.step;
        if (job.state === 'done') {
          sessionStorage.removeItem('capture-job');
          navigate(`#/new?draft=${job.draft}`);
          return;
        }
        if (job.state === 'error') {
          sessionStorage.removeItem('capture-job');
          error = job.message;
          failedJob = job.can_fallback ? jobId : null;
          return;
        }
        await sleep(1500);
      }
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  async function run(fn) {
    lastAction = fn;
    busy = true;
    error = '';
    step = '';
    try {
      const { job } = await fn();
      await follow(job);
    } catch (e) {
      error = e.message;
      busy = false;
    }
  }

  async function withoutAi() {
    try {
      const { draft } = await sendJson('POST', `api/capture/jobs/${failedJob}/fallback`);
      navigate(`#/new?draft=${draft}`);
    } catch (e) {
      error = e.message;
    }
  }

  // a job started before the page was left (or the phone locked) is picked up again
  const pending = sessionStorage.getItem('capture-job');
  if (pending) follow(pending);

  function fromLink() {
    run(() => sendJson('POST', 'api/capture/link', { url }));
  }
  function fromText() {
    run(() => sendJson('POST', 'api/capture/text', { text }));
  }
  function fromPhotos() {
    const form = new FormData();
    for (const f of photos) form.append('files', f, f.name);
    run(() => postForm('api/capture/photo', form));
  }
</script>

<TopBar title="Rezept hinzufügen" back="#/" />

<div class="page">
  {#if status && !status.available}
    <p class="card warn">
      Die KI von Home Assistant ist nicht erreichbar ({status.detail}). Link, Text und Foto brauchen sie;
      ein leeres Rezept oder der Datei-Import gehen trotzdem.
    </p>
  {/if}

  <div class="mode">
    <div class="segmented" role="tablist" aria-label="Quelle">
      {#each Object.entries(MODES) as [key, label]}
        <button role="tab" aria-selected={mode === key} class:active={mode === key} onclick={() => (mode = key)} disabled={busy}>{label}</button>
      {/each}
    </div>
  </div>

  <section class="card">
    {#if mode === 'link'}
      <label class="field">
        <span>Link zum Rezept</span>
        <input type="url" inputmode="url" autocomplete="off" bind:value={url} placeholder="https://…" disabled={busy}
               onkeydown={(e) => e.key === 'Enter' && url.trim() && fromLink()} />
      </label>
      <p class="muted small">Funktioniert mit den meisten Rezeptseiten (z. B. Chefkoch). Das Foto des Gerichts wird mit übernommen.</p>
      <button class="primary" onclick={fromLink} disabled={busy || !url.trim()}>Rezept übernehmen</button>
    {:else if mode === 'text'}
      <label class="field">
        <span>Rezept als Text</span>
        <textarea bind:value={text} rows="10" disabled={busy}
                  placeholder="Einfach drauflos diktieren oder tippen: Zutaten mit Mengen, dann die Schritte, gern auch Portionen und Zeiten."></textarea>
      </label>
      <p class="muted small">Statt zu tippen kannst du auch diktieren, wenn dein Gerät das anbietet.</p>
      <button class="primary" onclick={fromText} disabled={busy || text.trim().length < 20}>Entwurf erstellen</button>
    {:else}
      <p class="muted small">Rezeptkarte oder Buchseite fotografieren – bei mehreren Seiten bis zu 4 Fotos in der richtigen Reihenfolge. Die Fotos bleiben als Vorlage am Rezept.</p>
      <input class="hidden-input" type="file" accept="image/*" multiple bind:this={fileInput} onchange={choose} />
      {#if previews.length}
        <div class="thumbs">
          {#each previews as src, i}<img {src} alt="Seite {i + 1}" />{/each}
        </div>
      {/if}
      <div class="actions left">
        <button onclick={() => fileInput.click()} disabled={busy}>{photos.length ? 'Andere Fotos wählen' : 'Foto aufnehmen oder wählen'}</button>
        {#if photos.length}
          <button class="primary" onclick={fromPhotos} disabled={busy}>Rezept erkennen</button>
        {/if}
      </div>
    {/if}

    {#if busy}
      <p class="busy" role="status"><span class="spinner" aria-hidden="true"></span> <span>{step || 'Die KI liest das Rezept …'}<br /><span class="muted small-inline">Das dauert meist 10 bis 60 Sekunden. Du kannst die Seite verlassen – der Entwurf wird trotzdem fertig.</span></span></p>
    {/if}
    {#if error}
      <p class="error">{error}</p>
      <div class="actions left">
        {#if lastAction}<button onclick={() => run(lastAction)}>Erneut versuchen</button>{/if}
        {#if failedJob}<button onclick={withoutAi}>Ohne KI übernehmen</button>{/if}
      </div>
    {/if}
  </section>

  <p class="muted after">Danach siehst du einen Entwurf, den du prüfen und speichern kannst.</p>

  <section class="other">
    <h2>Oder</h2>
    <a class="btn" href="#/new">Leeres Rezept anlegen</a>
    <a class="btn" href="#/import">Cooklang-Dateien importieren</a>
  </section>
</div>

<style>
  .mode { display: flex; justify-content: center; margin-bottom: 14px; }
  .field { margin-bottom: 8px; }
  .small { font-size: 0.85rem; margin: 0 0 12px; }
  textarea { min-height: 220px; }
  .warn { background: color-mix(in srgb, var(--bad) 10%, var(--card)); }
  .hidden-input { display: none; }
  .thumbs { display: grid; grid-template-columns: repeat(auto-fill, minmax(90px, 1fr)); gap: 8px; margin-bottom: 12px; }
  .thumbs img { width: 100%; aspect-ratio: 3 / 4; object-fit: cover; border-radius: 12px; }
  .left { justify-content: flex-start; margin-top: 0; }
  .busy { display: flex; align-items: center; gap: 10px; margin: 14px 0 0; }
  .spinner {
    width: 20px; height: 20px; flex: none; border-radius: 50%;
    border: 3px solid var(--accent-soft); border-top-color: var(--accent); animation: spin 0.9s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }
  .after { font-size: 0.85rem; text-align: center; }
  .small-inline { font-size: 0.85rem; }
  .other { display: flex; flex-direction: column; gap: 10px; margin-top: 24px; }
  .other h2 { font-size: 1rem; margin: 0; color: var(--muted); }
  .other .btn { text-align: center; }
</style>
