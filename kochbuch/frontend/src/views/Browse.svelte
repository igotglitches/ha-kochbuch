<script>
  import { getJson, sendJson } from '../lib/api.js';
  import { ANY_TIME, STATUS_LABELS, TIME_STEPS, TIME_TICKS, allTags, filterRecipes, groupTags, ingredientHits, loadFilter, parseIngredients, timeStepLabel, toggle } from '../lib/filter.js';
  import RecipeCard from '../components/RecipeCard.svelte';
  import TopBar from '../components/TopBar.svelte';

  const saved = loadFilter(sessionStorage.getItem('browse-filter'));
  let q = $state(saved.q);
  let statuses = $state(saved.statuses);
  let tags = $state(saved.tags);
  let timeStep = $state(saved.timeStep);
  let have = $state(saved.have);
  let haveMode = $state(saved.haveMode);
  let open = $state(localStorage.getItem('browse-filter-open') === '1');
  let data = $state(null);
  let error = $state('');
  let busy = $state(false);
  let pinned = $state([]);

  const recipes = $derived(data?.recipes ?? []);
  const maxMinutes = $derived(TIME_STEPS[timeStep]);
  const tagGroups = $derived(groupTags(data?.tag_groups ?? [], allTags(recipes)));
  const haveTerms = $derived(parseIngredients(have));
  const shown = $derived(filterRecipes(recipes, { q, statuses, tags, maxMinutes, tagGroups, have: haveTerms, haveMode }));
  const haveHint = (r) => (haveTerms.length > 1 ? `${ingredientHits(r, haveTerms)} von ${haveTerms.length} Zutaten` : '');
  const pinnedSet = $derived(new Set(pinned));
  const pinnedRecipes = $derived(pinned.map((s) => recipes.find((r) => r.slug === s)).filter(Boolean));
  const timeActive = $derived(timeStep !== ANY_TIME);
  const activeCount = $derived(statuses.length + tags.length + (timeActive ? 1 : 0) + (haveTerms.length ? 1 : 0));
  const summary = $derived(
    [
      haveTerms.length ? `mit ${haveTerms.join(haveMode === 'all' ? ' + ' : ' oder ')}` : null,
      timeActive ? `bis ${timeStepLabel(timeStep)}` : null, ...statuses.map((s) => STATUS_LABELS[s] ?? s), ...tags]
      .filter(Boolean)
      .join(', '),
  );

  $effect(() => {
    sessionStorage.setItem('browse-filter', JSON.stringify({ q, statuses, tags, timeStep, have, haveMode }));
  });
  $effect(() => {
    localStorage.setItem('browse-filter-open', open ? '1' : '0');
  });

  function resetFilters() {
    statuses = [];
    tags = [];
    timeStep = ANY_TIME;
    have = '';
  }

  async function load() {
    try {
      data = await getJson('api/recipes');
      pinned = data.pinned ?? [];
      error = '';
      // drop tags that no longer exist (e.g. after deleting a recipe)
      const known = new Set(data.recipes.flatMap((r) => r.tags));
      tags = tags.filter((t) => known.has(t));
    } catch (e) {
      error = e.message;
    }
  }

  async function clearPins() {
    if (!confirm('Alle Pins entfernen? Die Rezepte selbst bleiben erhalten.')) return;
    try {
      pinned = (await sendJson('DELETE', 'api/pins')).pinned;
    } catch (e) {
      error = e.message;
    }
  }

  async function samples() {
    busy = true;
    try {
      await sendJson('POST', 'api/samples');
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  load();
</script>

<TopBar title="Kochbuch">
  <a class="btn ghost" href="#/import">Importieren</a>
</TopBar>

<div class="page">
  <div class="search-row">
    <input type="search" bind:value={q} placeholder="Suchen: Titel, Zutat, Tag …" enterkeyhint="search" />
    {#if recipes.length}
      <button class="filter-btn" class:on={activeCount > 0} aria-expanded={open} onclick={() => (open = !open)}>
        Filter{#if activeCount}<span class="count-badge">{activeCount}</span>{/if}
        <span class="chev" class:up={open} aria-hidden="true">▾</span>
      </button>
    {/if}
  </div>

  {#if open && recipes.length}
    <section class="card filters" aria-label="Filter">
      <fieldset>
        <legend>Zutaten vorhanden</legend>
        <input
          type="search"
          bind:value={have}
          placeholder="z. B. Hackfleisch, Zwiebeln, Paprika"
          aria-label="Vorhandene Zutaten, mit Komma getrennt"
          enterkeyhint="search"
        />
        <div class="have-mode">
          <span class="muted">Rezept enthält</span>
          <div class="segmented" role="group" aria-label="Wie viele der Zutaten">
            <button class:active={haveMode === 'any'} aria-pressed={haveMode === 'any'} onclick={() => (haveMode = 'any')}>mindestens eine</button>
            <button class:active={haveMode === 'all'} aria-pressed={haveMode === 'all'} onclick={() => (haveMode = 'all')}>alle</button>
          </div>
        </div>
      </fieldset>
      <fieldset>
        <legend>Gesamtzeit <span class="muted">bis</span> <b class="time-value">{timeStepLabel(timeStep)}</b></legend>
        <input
          class="time-slider"
          type="range"
          min="0"
          max={ANY_TIME}
          step="1"
          bind:value={timeStep}
          aria-label="Maximale Gesamtzeit"
          aria-valuetext={timeStepLabel(timeStep)}
        />
        <div class="ticks" aria-hidden="true">
          {#each TIME_TICKS as tick, i}<span class:on={i === timeStep}>{tick}</span>{/each}
        </div>
        {#if timeActive}<p class="muted hint">Rezepte ohne Zeitangabe werden ausgeblendet.</p>{/if}
      </fieldset>
      <fieldset>
        <legend>Status <span class="muted">(eins davon)</span></legend>
        <div class="checks">
          {#each Object.entries(STATUS_LABELS) as [key, label]}
            <label class="check">
              <input type="checkbox" checked={statuses.includes(key)} onchange={() => (statuses = toggle(statuses, key))} />
              <span class="badge s-{key}">{label}</span>
            </label>
          {/each}
        </div>
      </fieldset>
      {#if tagGroups.length}
        <p class="muted hint group-hint">Innerhalb einer Gruppe genügt einer der Haken, die Gruppen werden kombiniert.</p>
        {#each tagGroups as group (group.name)}
          <fieldset>
            <legend>{group.name}</legend>
            <div class="checks">
              {#each group.tags as t (t)}
                <label class="check">
                  <input type="checkbox" checked={tags.includes(t)} onchange={() => (tags = toggle(tags, t))} />
                  <span>{t}</span>
                </label>
              {/each}
            </div>
          </fieldset>
        {/each}
      {/if}
      <div class="filter-actions">
        <button class="ghost link" onclick={resetFilters} disabled={!activeCount}>Zurücksetzen</button>
        <button onclick={() => (open = false)}>Fertig</button>
      </div>
    </section>
  {:else if activeCount}
    <p class="active muted">
      Filter: <b>{summary}</b>
      <button class="ghost link" onclick={resetFilters}>Zurücksetzen</button>
    </p>
  {/if}

  {#if error}
    <p class="error">{error}</p>
  {:else if !data}
    <p class="muted">Lade Rezepte …</p>
  {:else if recipes.length === 0}
    <div class="card empty">
      <div class="big" aria-hidden="true">📖</div>
      <h2>Noch keine Rezepte</h2>
      <p class="muted">Leg dein erstes Rezept an oder probier die App mit ein paar Beispielrezepten aus.</p>
      <div class="actions center">
        <a class="btn primary" href="#/new">Neues Rezept</a>
        <a class="btn" href="#/import">Rezepte importieren</a>
        <button onclick={samples} disabled={busy}>Beispielrezepte anlegen</button>
      </div>
    </div>
  {:else}
    {#if pinnedRecipes.length && !q.trim() && !activeCount}
      <section class="pinned" aria-label="Angepinnt">
        <div class="section-head">
          <h2>📌 Angepinnt</h2>
          <button class="ghost link" onclick={clearPins}>Liste leeren</button>
        </div>
        <div class="grid">
          {#each pinnedRecipes as r (r.slug)}<RecipeCard recipe={r} pinned />{/each}
        </div>
      </section>
    {/if}
    {#if shown.length === 0}
    <p class="muted">Keine Rezepte passen zur Suche.</p>
    {:else}
    <p class="muted count">{shown.length} {shown.length === 1 ? 'Rezept' : 'Rezepte'}</p>
    <div class="grid">
      {#each shown as r (r.slug)}<RecipeCard recipe={r} pinned={pinnedSet.has(r.slug)} hint={haveHint(r)} />{/each}
    </div>
    {/if}
  {/if}

  <footer class="foot">
    <a class="muted" href="#/info">ⓘ Systeminfo</a>
  </footer>
</div>

{#if recipes.length}
  <a class="btn primary fab" href="#/new" aria-label="Neues Rezept">+</a>
{/if}

<style>
  .search-row { display: flex; gap: 8px; margin-bottom: 10px; }
  .search-row input { flex: 1; }
  .filter-btn { flex: none; background: var(--field); }
  .filter-btn.on { background: var(--accent-soft); color: var(--accent); }
  .count-badge {
    min-width: 22px; height: 22px; padding: 0 6px; border-radius: 999px; font-size: 0.8rem;
    background: var(--accent); color: var(--on-accent); display: inline-grid; place-items: center;
  }
  .chev { transition: transform 0.15s; }
  .chev.up { transform: rotate(180deg); }
  .filters { margin-bottom: 12px; }
  .time-value { color: var(--accent); }
  .time-slider { width: 100%; padding: 0; border: 0; min-height: 44px; background: transparent; accent-color: var(--accent); }
  .time-slider:focus { outline: none; }
  .time-slider:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 14px; }
  .ticks span { white-space: nowrap; }
  .ticks { display: flex; justify-content: space-between; font-size: 0.8rem; color: var(--muted); margin: -6px 2px 0; }
  .ticks span { width: 2.2em; text-align: center; }
  .ticks span:first-child { text-align: left; }
  .ticks span:last-child { text-align: right; }
  .ticks .on { color: var(--accent); font-weight: 700; }
  .hint { font-size: 0.8rem; margin: 6px 0 0; }
  .group-hint { margin: 0 0 8px; }
  fieldset { border: 0; padding: 0; margin: 0 0 12px; }
  legend { font-weight: 700; padding: 0; margin-bottom: 4px; }
  legend .muted { font-weight: 400; font-size: 0.85rem; }
  .checks { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 0 12px; }
  .check { display: flex; align-items: center; gap: 10px; min-height: 44px; cursor: pointer; }
  .check input { width: 22px; height: 22px; min-height: 22px; flex: none; accent-color: var(--accent); }
  .filter-actions { display: flex; justify-content: space-between; align-items: center; }
  .link { min-height: 40px; padding: 0 8px; color: var(--accent); }
  .active { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; margin: 0 0 8px; font-size: 0.9rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 12px; }
  .count { font-size: 0.85rem; margin: 4px 0 8px; }
  .empty { text-align: center; padding: 28px 16px; margin-top: 16px; }
  .big { font-size: 3.5rem; }
  .center { justify-content: center; }
  .pinned { margin-bottom: 18px; }
  .have-mode { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 10px; margin-top: 8px; font-size: 0.9rem; }
  fieldset input[type='search'] { width: 100%; }
  .section-head { display: flex; justify-content: space-between; align-items: center; margin: 0 0 6px; }
  .section-head h2 { font-size: 1rem; margin: 0; }
  .foot { text-align: center; padding: 28px 0 96px; font-size: 0.85rem; }
  .foot a { color: var(--muted); text-decoration: none; display: inline-block; padding: 10px; }
</style>
