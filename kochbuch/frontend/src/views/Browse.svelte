<script>
  import { getJson, sendJson } from '../lib/api.js';
  import { STATUS_LABELS, allTags, filterRecipes } from '../lib/filter.js';
  import RecipeCard from '../components/RecipeCard.svelte';
  import TopBar from '../components/TopBar.svelte';

  const saved = JSON.parse(sessionStorage.getItem('browse-filter') || '{}');
  let q = $state(saved.q ?? '');
  let status = $state(saved.status ?? '');
  let tag = $state(saved.tag ?? '');
  let data = $state(null);
  let error = $state('');
  let busy = $state(false);

  const recipes = $derived(data?.recipes ?? []);
  const shown = $derived(filterRecipes(recipes, { q, status, tag }));
  const tags = $derived(allTags(recipes));

  $effect(() => {
    sessionStorage.setItem('browse-filter', JSON.stringify({ q, status, tag }));
  });

  async function load() {
    try {
      data = await getJson('api/recipes');
      error = '';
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
  <a class="btn ghost" href="#/info" aria-label="Systeminfo">ⓘ</a>
</TopBar>

<div class="page">
  <input class="search" type="search" bind:value={q} placeholder="Suchen: Titel, Zutat, Tag …" enterkeyhint="search" />

  <div class="chips" role="group" aria-label="Status">
    <button class="chip" class:active={!status} onclick={() => (status = '')}>Alle</button>
    {#each Object.entries(STATUS_LABELS) as [key, label]}
      <button class="chip" class:active={status === key} onclick={() => (status = status === key ? '' : key)}>{label}</button>
    {/each}
  </div>
  {#if tags.length}
    <div class="chips" role="group" aria-label="Tags">
      {#each tags as t}
        <button class="chip" class:active={tag === t} onclick={() => (tag = tag === t ? '' : t)}>#{t}</button>
      {/each}
    </div>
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
        <button onclick={samples} disabled={busy}>Beispielrezepte anlegen</button>
      </div>
    </div>
  {:else if shown.length === 0}
    <p class="muted">Keine Rezepte passen zur Suche.</p>
  {:else}
    <p class="muted count">{shown.length} {shown.length === 1 ? 'Rezept' : 'Rezepte'}</p>
    <div class="grid">
      {#each shown as r (r.slug)}<RecipeCard recipe={r} />{/each}
    </div>
  {/if}
</div>

{#if recipes.length}
  <a class="btn primary fab" href="#/new" aria-label="Neues Rezept">+</a>
{/if}

<style>
  .search { margin-bottom: 10px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 12px; }
  .count { font-size: 0.85rem; margin: 4px 0 8px; }
  .empty { text-align: center; padding: 28px 16px; margin-top: 16px; }
  .big { font-size: 3.5rem; }
  .center { justify-content: center; }
</style>
