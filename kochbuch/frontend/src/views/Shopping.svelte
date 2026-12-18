<script>
  import Icon from '../components/Icon.svelte';
  // Shopping list (#15): all ingredients of the pinned recipes, scaled and combined,
  // shown as a plain list to copy into a separate shopping app.
  import { getJson, sendJson } from '../lib/api.js';
  import { formatServings } from '../lib/filter.js';
  import TopBar from '../components/TopBar.svelte';

  const readJson = (key, fallback) => {
    try {
      return JSON.parse(localStorage.getItem(key)) ?? fallback;
    } catch {
      return fallback;
    }
  };

  let pinned = $state(null);
  let servings = $state(readJson('shopping-servings', {})); // slug -> servings (only when changed)
  let preview = $state(null);
  let error = $state('');
  let copied = $state(false);

  const items = $derived(preview?.items ?? []);
  const lineOf = (i) => `${i.text}${i.optional ? ' (optional)' : ''}`;

  $effect(() => localStorage.setItem('shopping-servings', JSON.stringify(servings)));

  async function load() {
    try {
      pinned = (await getJson('api/pins')).pinned;
      // forget settings of recipes that are no longer pinned
      servings = Object.fromEntries(Object.entries(servings).filter(([s]) => pinned.includes(s)));
      await refresh();
    } catch (e) {
      error = e.message;
    }
  }

  async function refresh() {
    if (!pinned?.length) return;
    preview = await sendJson('POST', 'api/shopping/preview', {
      recipes: pinned.map((slug) => ({ slug, servings: servings[slug] ?? null })),
    });
  }

  async function step(recipe, delta) {
    const current = recipe.servings ?? recipe.base_servings;
    const next = Math.max(1, Math.round(current) + delta);
    if (next === current) return;
    servings = { ...servings, [recipe.slug]: next === recipe.base_servings ? undefined : next };
    try {
      await refresh();
    } catch (e) {
      error = e.message;
    }
  }

  async function unpin(recipe) {
    try {
      pinned = (await sendJson('DELETE', `api/pins/${encodeURIComponent(recipe.slug)}`)).pinned;
      if (pinned.length) await refresh();
      else preview = null;
    } catch (e) {
      error = e.message;
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(items.map(lineOf).join('\n'));
      copied = true;
      setTimeout(() => (copied = false), 2500);
    } catch {
      error = 'Kopieren hat nicht geklappt – bitte die Liste von Hand markieren.';
    }
  }

  load();
</script>

<TopBar title="Einkaufsliste" back="#/" />

<div class="page">
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if pinned === null}
    <p class="muted">Lade …</p>
  {:else if !pinned.length}
    <div class="card">
      <p>Noch kein Rezept angepinnt. Pinne die Rezepte an, die du kochen willst (<Icon name="pin" /> auf der Rezeptseite) –
        die Einkaufsliste fasst dann alle Zutaten zusammen.</p>
      <a class="btn" href="#/">Zur Übersicht</a>
    </div>
  {:else if preview}
    <section class="card">
      <h2>Rezepte</h2>
      <ul class="recipes">
        {#each preview.recipes as r (r.slug)}
          <li>
            <a href={`#/r/${encodeURIComponent(r.slug)}`} class="rtitle">{r.title}</a>
            {#if r.base_servings}
              <div class="stepper" aria-label={`Portionen für ${r.title}`}>
                <button class="icon" onclick={() => step(r, -1)} aria-label={`Weniger Portionen: ${r.title}`}><Icon name="minus" /></button>
                <b>{formatServings(r.servings)}</b>
                <button class="icon" onclick={() => step(r, 1)} aria-label={`Mehr Portionen: ${r.title}`}><Icon name="plus" /></button>
              </div>
            {/if}
            <button class="ghost icon unpin" onclick={() => unpin(r)} aria-label={`${r.title} von der Liste nehmen`} title="Nicht mehr anpinnen"><Icon name="x" /></button>
          </li>
        {/each}
      </ul>
    </section>

    <section class="card">
      <div class="head">
        <h2>Zutaten</h2>
        <button class="primary" onclick={copy} disabled={!items.length}>{#if copied}Kopiert <Icon name="check" />{:else}Liste kopieren{/if}</button>
      </div>
      <ul class="items" aria-label="Einkaufsliste">
        {#each items as i (i.key)}
          <li>
            <span>{#if i.quantity}<b class="qty">{i.quantity}</b>{' '}{/if}{i.name}{#if i.optional}<span class="muted"> (optional)</span>{/if}</span>
            {#if preview.recipes.length > 1}<span class="from">{i.recipes.join(', ')}</span>{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>

<style>
  h2 { margin: 0 0 8px; font-size: 1.1rem; }
  section + section { margin-top: 14px; }
  ul { list-style: none; padding: 0; margin: 0; }
  .recipes li { display: flex; align-items: center; gap: 8px; min-height: 52px; border-bottom: 1px solid var(--line); }
  .recipes li:last-child { border-bottom: 0; }
  .rtitle { flex: 1; color: inherit; font-weight: 600; text-decoration: none; hyphens: auto; -webkit-hyphens: auto; overflow-wrap: break-word; min-width: 0; }
  .stepper { display: flex; align-items: center; gap: 6px; }
  .stepper b { min-width: 2.5ch; text-align: center; }
  .stepper button { font-size: 1.3rem; }
  .unpin { color: var(--muted); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 4px; }
  .head h2 { margin: 0; }
  .items li { padding: 9px 0; border-bottom: 1px solid var(--line); }
  .items li:last-child { border-bottom: 0; }
  .from { display: block; color: var(--muted); font-size: 0.8rem; margin-top: 2px; }
</style>
