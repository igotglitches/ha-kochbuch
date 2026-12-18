<script>
  import Icon from '../components/Icon.svelte';
  import { getJson, sendJson } from '../lib/api.js';
  import { ANY_TIME, DISLIKED, STATUS_LABELS, TIME_STEPS, TIME_TICKS, allTags, closestRecipes, cycleTag, filterRecipes, tagState, groupTags, ingredientHits, loadFilter, parseIngredients, timeStepLabel, toggle } from '../lib/filter.js';
  import RecipeCard from '../components/RecipeCard.svelte';
  import TopBar from '../components/TopBar.svelte';

  const saved = loadFilter(sessionStorage.getItem('browse-filter'));
  let q = $state(saved.q);
  let statuses = $state(saved.statuses);
  let tags = $state(saved.tags);
  let excluded = $state(saved.excluded);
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
  const filterOpts = $derived({ q, statuses, tags, excluded, maxMinutes, tagGroups, have: haveTerms, haveMode });
  const shown = $derived(filterRecipes(recipes, filterOpts));
  // nothing matches every filter: show the nearest recipes and say so (#13)
  const closest = $derived(shown.length ? null : closestRecipes(recipes, filterOpts));
  const haveHint = (r) => (haveTerms.length > 1 ? `${ingredientHits(r, haveTerms)} von ${haveTerms.length} Zutaten` : '');
  const pinnedSet = $derived(new Set(pinned));
  const pinnedRecipes = $derived(pinned.map((s) => recipes.find((r) => r.slug === s)).filter(Boolean));
  const timeActive = $derived(timeStep !== ANY_TIME);
  // the default exclusion is not an "active filter": no badge, no summary entry
  const chosenOut = $derived(excluded.filter((t) => t !== DISLIKED));
  const activeCount = $derived(statuses.length + tags.length + chosenOut.length + (timeActive ? 1 : 0) + (haveTerms.length ? 1 : 0));
  const summary = $derived(
    [
      haveTerms.length ? `mit ${haveTerms.join(haveMode === 'all' ? ' + ' : ' oder ')}` : null,
      timeActive ? `bis ${timeStepLabel(timeStep)}` : null, ...statuses.map((s) => STATUS_LABELS[s] ?? s), ...tags, ...chosenOut.map((t) => `ohne ${t}`)]
      .filter(Boolean)
      .join(', '),
  );

  $effect(() => {
    sessionStorage.setItem('browse-filter', JSON.stringify({ q, statuses, tags, excluded, timeStep, have, haveMode }));
  });
  $effect(() => {
    localStorage.setItem('browse-filter-open', open ? '1' : '0');
  });

  function resetFilters() {
    statuses = [];
    tags = [];
    excluded = [DISLIKED];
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
      excluded = excluded.filter((t) => known.has(t) || t === DISLIKED);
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

<TopBar title="Kochbuch" hideInHA />

<div class="page">
  {#if pinnedRecipes.length}
    <section class="pinned" aria-label="Angepinnt">
      <div class="section-head">
        <h2><Icon name="pin" /> Angepinnt</h2>
        <button class="ghost link" onclick={clearPins}>Liste leeren</button>
      </div>
      <a class="btn shop" href="#/shopping"><Icon name="cart" /> Einkaufsliste</a>
      <div class="grid">
        {#each pinnedRecipes as r (r.slug)}<RecipeCard recipe={r} pinned />{/each}
      </div>
    </section>
  {/if}

  <div class="search-row">
    <input type="search" bind:value={q} placeholder="Suchen: Titel, Zutat, Tag …" enterkeyhint="search" />
    {#if recipes.length}
      <button class="filter-btn" class:on={activeCount > 0} aria-expanded={open} onclick={() => (open = !open)}>
        Filter{#if activeCount}<span class="count-badge">{activeCount}</span>{/if}
        <span class="chev" class:up={open} aria-hidden="true"><Icon name="chevron" /></span>
      </button>
    {/if}
  </div>

  {#if open && recipes.length}
    <section class="card filters" aria-label="Filter">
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
        <p class="muted hint group-hint">Innerhalb einer Gruppe genügt einer der Haken, die Gruppen werden kombiniert. Ein zweiter Klick schließt den Begriff aus (<Icon name="x" />), ein dritter hebt das wieder auf.</p>
        {#each tagGroups as group (group.name)}
          <fieldset>
            <legend>{group.name}</legend>
            <div class="checks">
              {#each group.tags as t (t)}
                {@const st = tagState(t, tags, excluded)}
                <!-- three states: off -> with (✓) -> without (✕); aria "mixed" stands for "excluded" -->
                <div
                  class="check tri"
                  role="checkbox"
                  tabindex="0"
                  aria-label={t}
                  aria-checked={st === 'in' ? 'true' : st === 'out' ? 'mixed' : 'false'}
                  title={st === 'out' ? `ohne ${t}` : st === 'in' ? `mit ${t}` : t}
                  onclick={() => ({ tags, excluded } = cycleTag({ tags, excluded }, t))}
                  onkeydown={(e) => {
                    if (e.key === ' ' || e.key === 'Enter') {
                      e.preventDefault();
                      ({ tags, excluded } = cycleTag({ tags, excluded }, t));
                    }
                  }}
                >
                  <span class="box {st}" aria-hidden="true">
                    {#if st === 'in'}
                      <svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
                    {:else if st === 'out'}
                      <svg viewBox="0 0 24 24"><path d="M7 7l10 10M17 7L7 17" /></svg>
                    {/if}
                  </span>
                  <span class:struck={st === 'out'}>{t}</span>
                  {#if st === 'out'}<span class="sr">ausgeschlossen</span>{/if}
                </div>
              {/each}
            </div>
          </fieldset>
        {/each}
      {/if}
      <fieldset>
        <legend>Rezeptsuche anhand vorhandener Zutaten</legend>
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
      <div class="filter-actions">
        <button class="ghost link" onclick={resetFilters} disabled={!activeCount && excluded.includes(DISLIKED)}>Zurücksetzen</button>
        <button onclick={() => (open = false)}>Fertig</button>
      </div>
    </section>
  {:else if activeCount}
    <p class="active-summary muted">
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
      <div class="big"><Icon name="book" /></div>
      <h2>Noch keine Rezepte</h2>
      <p class="muted">Leg dein erstes Rezept an oder probier die App mit ein paar Beispielrezepten aus.</p>
      <div class="actions center">
        <a class="btn primary" href="#/capture">Rezept hinzufügen</a>
        <a class="btn" href="#/import">Rezepte importieren</a>
        <button onclick={samples} disabled={busy}>Beispielrezepte anlegen</button>
      </div>
    </div>
  {:else}
    {#if shown.length === 0 && closest?.recipes.length}
    <div class="near-note" role="status">
      <b>Kein Rezept erfüllt alle Filter.</b>
      Diese {closest.recipes.length === 1 ? 'erfüllt' : 'erfüllen'} {closest.met} von {closest.total}:
    </div>
    <div class="grid">
      {#each closest.recipes as { recipe, missing } (recipe.slug)}
        <RecipeCard {recipe} pinned={pinnedSet.has(recipe.slug)} {missing} />
      {/each}
    </div>
    {:else if shown.length === 0}
    <p class="muted">Keine Rezepte passen zur Suche.</p>
    {:else}
    <p class="muted count">{shown.length} {shown.length === 1 ? 'Rezept' : 'Rezepte'}</p>
    <div class="grid">
      {#each shown as r (r.slug)}<RecipeCard recipe={r} pinned={pinnedSet.has(r.slug)} hint={haveHint(r)} />{/each}
    </div>
    {/if}
  {/if}

  <footer class="foot">
    <a class="muted" href="#/info"><Icon name="info" /> Systeminfo</a>
  </footer>
</div>

{#if recipes.length}
  <a class="btn primary fab" href="#/capture" aria-label="Rezept hinzufügen">
    <!-- drawn, not the "+" glyph: font metrics put a text plus off-centre -->
    <svg viewBox="0 0 24 24" width="26" height="26" aria-hidden="true">
      <path d="M12 4v16M4 12h16" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" />
    </svg>
  </a>
{/if}

<style>
  .shop { margin: 0 0 10px; }
  .near-note {
    margin: 0 0 10px; padding: 10px 12px; border-radius: 12px;
    background: var(--accent-soft); color: var(--text, inherit);
  }
  .search-row { display: flex; gap: 8px; margin-bottom: 10px; }
  .search-row input { flex: 1; }
  .filter-btn { flex: none; background: var(--field); }
  .search-row input::placeholder { color: var(--muted); }
  @media (prefers-color-scheme: light) {
    .search-row input:not(:focus), .filter-btn { background: var(--card); }
  }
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
  .tri { user-select: none; -webkit-user-select: none; -webkit-tap-highlight-color: transparent; }
  .tri:focus { outline: none; }
  .tri:focus-visible .box { outline: 2px solid var(--accent); outline-offset: 2px; }
  .box {
    width: 22px; height: 22px; flex: none; border-radius: 6px; display: grid; place-items: center;
    border: 2px solid color-mix(in srgb, var(--muted) 70%, transparent); background: var(--card);
  }
  .box.in { background: var(--accent); border-color: var(--accent); }
  .box.out { background: var(--bad); border-color: var(--bad); }
  .box svg { width: 16px; height: 16px; fill: none; stroke: #fff; stroke-width: 3; stroke-linecap: round; stroke-linejoin: round; }
  .struck { text-decoration: line-through; text-decoration-color: var(--bad); color: var(--muted); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .filter-actions { display: flex; justify-content: space-between; align-items: center; }
  .link { min-height: 40px; padding: 0 8px; color: var(--accent); }
  .active-summary { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; margin: 0 0 8px; font-size: 0.9rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 12px; }
  .count { font-size: 0.85rem; margin: 4px 0 8px; }
  .empty { text-align: center; padding: 28px 16px; margin-top: 16px; }
  .big { font-size: 3.5rem; --icon-stroke: 1.5; }
  .center { justify-content: center; }
  .pinned { margin-bottom: 18px; }
  .have-mode { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 10px; margin-top: 8px; font-size: 0.9rem; }
  fieldset input[type='search'] { width: 100%; }
  .section-head { display: flex; justify-content: space-between; align-items: center; margin: 0 0 6px; }
  .section-head h2 { font-size: 1rem; margin: 0; }
  .foot { text-align: center; padding: 28px 0 96px; font-size: 0.85rem; }
  .foot a { color: var(--muted); text-decoration: none; display: inline-block; padding: 10px; }
</style>
