<script>
  // Shopping list (#15): all ingredients of the pinned recipes, scaled and combined,
  // sent to a Home Assistant to-do list.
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
  let have = $state(readJson('shopping-have', [])); // item keys ticked off as "hab ich schon"
  let preview = $state(null);
  let todo = $state(null);
  let entity = $state('');
  let error = $state('');
  let busy = $state(false);
  let sent = $state('');
  let copied = $state(false);

  const items = $derived(preview?.items ?? []);
  const haveSet = $derived(new Set(have));
  // optional ingredients start unticked: buy only on purpose
  const wanted = $derived(items.filter((i) => !haveSet.has(i.key) && !(i.optional && !have.includes(`+${i.key}`))));
  const listName = $derived(todo?.lists.find((l) => l.entity_id === entity)?.name ?? entity);

  $effect(() => localStorage.setItem('shopping-servings', JSON.stringify(servings)));
  $effect(() => localStorage.setItem('shopping-have', JSON.stringify(have)));

  function isWanted(item) {
    return wanted.includes(item);
  }

  function toggleItem(item) {
    sent = '';
    if (item.optional) {
      const k = `+${item.key}`;
      have = have.includes(k) ? have.filter((x) => x !== k) : [...have, k];
    } else {
      have = haveSet.has(item.key) ? have.filter((x) => x !== item.key) : [...have, item.key];
    }
  }

  async function load() {
    try {
      pinned = (await getJson('api/pins')).pinned;
      // forget settings of recipes that are no longer pinned
      servings = Object.fromEntries(Object.entries(servings).filter(([s]) => pinned.includes(s)));
      await refresh();
      todo = await getJson('api/shopping/lists');
      entity = todo.entity ?? '';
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
    sent = '';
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

  async function send() {
    busy = true;
    error = '';
    sent = '';
    try {
      const res = await sendJson('POST', 'api/shopping/send', {
        entity_id: entity,
        items: wanted.map((i) => ({ item: i.text, description: i.recipes.join(', ') })),
      });
      sent = `${res.sent} ${res.sent === 1 ? 'Eintrag' : 'Einträge'} auf „${listName}“ gesetzt.`;
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  async function copy() {
    const text = wanted.map((i) => `- ${i.text}`).join('\n');
    try {
      await navigator.clipboard.writeText(text);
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
      <p>Noch kein Rezept angepinnt. Pinne die Rezepte an, die du kochen willst (📌 auf der Rezeptseite) –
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
                <button class="icon" onclick={() => step(r, -1)} aria-label={`Weniger Portionen: ${r.title}`}>−</button>
                <b>{formatServings(r.servings)}</b>
                <button class="icon" onclick={() => step(r, 1)} aria-label={`Mehr Portionen: ${r.title}`}>+</button>
              </div>
            {/if}
            <button class="ghost icon unpin" onclick={() => unpin(r)} aria-label={`${r.title} von der Liste nehmen`} title="Nicht mehr anpinnen">✕</button>
          </li>
        {/each}
      </ul>
    </section>

    <section class="card">
      <h2>Zutaten</h2>
      <p class="muted hint">Was du schon im Haus hast, einfach abhaken – es kommt dann nicht auf die Liste.</p>
      <ul class="items">
        {#each items as i (i.key)}
          <li>
            <label class="item" class:off={!isWanted(i)}>
              <input type="checkbox" checked={isWanted(i)} onchange={() => toggleItem(i)} />
              <span>
                <span class="itext">{#if i.quantity}<b class="qty">{i.quantity}</b>{' '}{/if}{i.name}</span>
                {#if i.optional}<span class="opt"> (optional)</span>{/if}
                {#if preview.recipes.length > 1}<span class="from">{i.recipes.join(', ')}</span>{/if}
              </span>
            </label>
          </li>
        {/each}
      </ul>
    </section>

    <section class="card send">
      {#if todo?.available && todo.lists.length}
        <label class="field">
          <span>Auf welche Liste in Home Assistant?</span>
          <select bind:value={entity}>
            {#each todo.lists as l}<option value={l.entity_id}>{l.name}</option>{/each}
          </select>
        </label>
        <button class="primary" onclick={send} disabled={busy || !wanted.length || !entity}>
          {busy ? 'Übertrage …' : `${wanted.length} ${wanted.length === 1 ? 'Zutat' : 'Zutaten'} auf „${listName}“ setzen`}
        </button>
      {:else if todo}
        <p class="muted">
          {todo.available ? 'In Home Assistant gibt es keine To-do-Liste.' : todo.detail}
          Du kannst die Liste kopieren und woanders einfügen.
        </p>
      {/if}
      <button onclick={copy} disabled={!wanted.length}>{copied ? 'Kopiert ✓' : 'Liste kopieren'}</button>
      {#if sent}<p class="ok" role="status">✓ {sent}</p>{/if}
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
  .hint { margin: 0 0 6px; font-size: 0.85rem; }
  .item { display: flex; align-items: flex-start; gap: 12px; padding: 10px 0; cursor: pointer; border-bottom: 1px solid var(--line); }
  .items li:last-child .item { border-bottom: 0; }
  .item input { width: 22px; height: 22px; min-height: 22px; flex: none; margin: 1px 0 0; accent-color: var(--accent); }
  .item.off .itext { text-decoration: line-through; color: var(--muted); }
  .item.off .qty { color: var(--muted); }
  .opt { color: var(--muted); font-size: 0.85rem; }
  .from { display: block; color: var(--muted); font-size: 0.8rem; margin-top: 2px; }
  .send { display: flex; flex-direction: column; gap: 10px; }
  .send .field { margin: 0; }
  .ok { color: var(--ok); font-weight: 600; margin: 0; }
</style>
