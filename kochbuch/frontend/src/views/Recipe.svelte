<script>
  import { getJson, photoUrl, query, sendJson, uploadFile } from '../lib/api.js';
  import { STATUS_LABELS, formatServings } from '../lib/filter.js';
  import { recipeHash } from '../lib/routes.js';
  import { navigate } from '../lib/router.svelte.js';
  import StepText from '../components/StepText.svelte';
  import TopBar from '../components/TopBar.svelte';

  let { slug, params } = $props();

  let recipe = $state(null);
  let error = $state('');
  let uploading = $state(false);
  let checked = $state({});
  let fileInput = $state();
  let pinned = $state(false);

  getJson('api/pins')
    .then((p) => (pinned = p.pinned.includes(slug)))
    .catch(() => {});

  async function togglePin() {
    try {
      const res = await sendJson(pinned ? 'DELETE' : 'PUT', `api/pins/${encodeURIComponent(slug)}`);
      pinned = res.pinned.includes(slug);
    } catch (e) {
      alert(e.message);
    }
  }

  // form editor state
  let shape = $state('rund');
  let d = $state('');
  let a = $state('');
  let b = $state('');

  const scaleParams = $derived({ servings: params.servings, form: params.form, units: params.units });

  $effect(() => {
    const qs = query(scaleParams);
    getJson(`api/recipes/${encodeURIComponent(slug)}${qs}`)
      .then((r) => {
        recipe = r;
        error = '';
        const f = r.scaling.form;
        if (f) {
          shape = f.shape;
          d = f.d ?? '';
          a = f.a ?? '';
          b = f.b ?? '';
        }
      })
      .catch((e) => (error = e.message));
  });

  function setParams(next) {
    navigate(recipeHash(slug, '', { ...scaleParams, ...next }), { replace: true });
  }

  function stepServings(delta) {
    const current = recipe.scaling.servings ?? recipe.scaling.base_servings;
    const next = Math.max(1, Math.round(current) + delta);
    setParams({ servings: next === recipe.scaling.base_servings ? '' : next, form: '' });
  }

  function applyForm() {
    const value = shape === 'rund' ? (d ? `rund ${d}` : '') : a && b ? `${a}x${b}` : '';
    if (value) setParams({ form: value, servings: '' });
  }

  function reset() {
    navigate(recipeHash(slug), { replace: true });
  }

  async function onPhoto(e) {
    const file = e.currentTarget.files?.[0];
    if (!file) return;
    uploading = true;
    try {
      const res = await uploadFile(`api/recipes/${encodeURIComponent(slug)}/photo`, file);
      recipe.photo_version = res.photo_version;
    } catch (err) {
      alert(`Foto konnte nicht gespeichert werden: ${err.message}`);
    } finally {
      uploading = false;
      e.currentTarget.value = '';
    }
  }

  // "https://www.chefkoch.de/rezepte/..." -> "chefkoch.de"
  function sourceLabel(url) {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url;
    }
  }

  const scaled = $derived(recipe && (recipe.scaling.factor !== 1 || recipe.scaling.metric));
  const photo = $derived(recipe ? photoUrl(slug, recipe.photo_version) : null);
</script>

<TopBar title={recipe?.title ?? ''} back="#/">
  <button
    class="icon pin"
    class:on={pinned}
    aria-pressed={pinned}
    aria-label={pinned ? 'Nicht mehr anpinnen' : 'Anpinnen'}
    title={pinned ? 'Nicht mehr anpinnen' : 'Anpinnen'}
    onclick={togglePin}>
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
      {#if pinned}
        <path fill="currentColor" d="M16 9V4h1a1 1 0 0 0 0-2H7a1 1 0 0 0 0 2h1v5c0 1.66-1.34 3-3 3v2h5.97v7l1 1 1-1v-7H19v-2c-1.66 0-3-1.34-3-3z"/>
      {:else}
        <path fill="currentColor" d="M14 4v5c0 1.12.37 2.16 1 3H9c.65-.86 1-1.9 1-3V4h4m3-2H7a1 1 0 0 0 0 2h1v5c0 1.66-1.34 3-3 3v2h5.97v7l1 1 1-1v-7H19v-2c-1.66 0-3-1.34-3-3V4h1a1 1 0 0 0 0-2z"/>
      {/if}
    </svg>
  </button>
  <a class="btn" href={recipeHash(slug, 'edit')}>Bearbeiten</a>
</TopBar>

{#if error}
  <div class="page"><p class="error">{error}</p></div>
{:else if recipe}
  {#if photo}
    <img class="hero" src={photo} alt="Foto: {recipe.title}" />
  {/if}
  <div class="page">
    <h1>{recipe.title}</h1>
    <div class="meta">
      <span class="badge s-{recipe.status}">{STATUS_LABELS[recipe.status] ?? recipe.status}</span>
      {#each recipe.tags as t}<span class="tag">{t}</span>{/each}
    </div>
    {#if recipe.times.active_label || recipe.times.total_label}
      <p class="times">
        {#if recipe.times.active_label}<span>👐 Arbeitszeit <b>{recipe.times.active_label}</b></span>{/if}
        {#if recipe.times.cook_label}<span>🔥 Koch-/Backzeit <b>{recipe.times.cook_label}</b></span>{/if}
        {#if recipe.times.total_label}<span>⏱ Gesamt <b>{recipe.times.total_label}</b></span>{/if}
      </p>
    {/if}
    {#if recipe.source || recipe.author}
      <p class="source muted">Quelle:
        {#if /^https?:\/\//.test(recipe.source)}<a href={recipe.source} target="_blank" rel="noopener">{sourceLabel(recipe.source)}</a>{:else}{recipe.source}{/if}{#if recipe.author}{recipe.source ? ' · ' : ''}von {recipe.author}{/if}
      </p>
    {/if}

    <a class="btn primary cook" href={recipeHash(slug, 'cook', scaleParams)}>Kochen starten</a>

    <section class="card scale">
      {#if recipe.scaling.base_servings}
        <div class="scale-row">
          <span>Portionen</span>
          <div class="stepper">
            <button class="icon" onclick={() => stepServings(-1)} aria-label="Weniger">−</button>
            <b>{formatServings(recipe.scaling.servings)}</b>
            <button class="icon" onclick={() => stepServings(1)} aria-label="Mehr">+</button>
          </div>
        </div>
      {/if}
      {#if recipe.scaling.base_form}
        <div class="scale-row form">
          <span>Form</span>
          <div class="form-inputs">
            <select bind:value={shape} onchange={applyForm} aria-label="Formtyp">
              <option value="rund">rund</option>
              <option value="eckig">eckig</option>
            </select>
            {#if shape === 'rund'}
              <label class="unit">Ø<input type="number" inputmode="decimal" min="5" max="60" bind:value={d} onchange={applyForm} aria-label="Durchmesser in cm" />cm</label>
            {:else}
              <label class="unit"><input type="number" inputmode="decimal" min="5" bind:value={a} onchange={applyForm} aria-label="Länge in cm" />×<input type="number" inputmode="decimal" min="5" bind:value={b} onchange={applyForm} aria-label="Breite in cm" />cm</label>
            {/if}
          </div>
        </div>
        <p class="hint muted">Original: {recipe.scaling.base_form.label}</p>
      {/if}
      {#if recipe.has_imperial}
        <div class="scale-row">
          <span>Einheiten</span>
          <div class="segmented">
            <button class:active={!recipe.scaling.metric} onclick={() => setParams({ units: '' })}>Original</button>
            <button class:active={recipe.scaling.metric} onclick={() => setParams({ units: 'metric' })}>Metrisch</button>
          </div>
        </div>
      {/if}
      {#if scaled}
        <p class="factor">
          Mengen × {formatServings(recipe.scaling.factor)}
          <button class="ghost link" onclick={reset}>Zurücksetzen</button>
        </p>
      {/if}
    </section>

    <section>
      <h2>Zutaten</h2>
      <ul class="ingredients">
        {#each recipe.ingredients as ing, i}
          <li>
            <label class:done={checked[i]}>
              <input type="checkbox" bind:checked={checked[i]} />
              <span class="q">{ing.quantity}</span>
              <span>{ing.name}{#if ing.notes.length}<span class="muted">, {ing.notes.join(', ')}</span>{/if}{#if ing.optional}<span class="muted"> (optional)</span>{/if}</span>
            </label>
          </li>
        {/each}
      </ul>
      {#if recipe.cookware.length}
        <p class="muted ware">Benötigt: {recipe.cookware.join(', ')}</p>
      {/if}
    </section>

    <section>
      <h2>Zubereitung</h2>
      {#each recipe.blocks as block}
        {#if block.type === 'section'}
          <h3 class="section">{block.name}</h3>
        {:else if block.type === 'note'}
          <aside class="note sq">💡 {block.text}</aside>
        {:else}
          <div class="step">
            <span class="num">{block.number}</span>
            <p><StepText items={block.items} /></p>
          </div>
        {/if}
      {/each}
    </section>

    {#if recipe.originals}
      <section>
        <h2>Vorlage</h2>
        <div class="originals">
          {#each Array.from({ length: recipe.originals }, (_, i) => i + 1) as n}
            <a href={`api/recipes/${encodeURIComponent(slug)}/original/${n}`} target="_blank" rel="noopener">
              <img src={`api/recipes/${encodeURIComponent(slug)}/original/${n}`} alt="Vorlage Seite {n}" loading="lazy" />
            </a>
          {/each}
        </div>
      </section>
    {/if}

    <section class="photo-actions">
      <input bind:this={fileInput} type="file" accept="image/*" onchange={onPhoto} hidden />
      <button onclick={() => fileInput.click()} disabled={uploading}>
        <svg class="cam" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5"/></svg>
        {uploading ? 'Lade hoch …' : photo ? 'Foto ändern' : 'Foto hinzufügen'}
      </button>
    </section>
  </div>
{:else}
  <div class="page"><p class="muted">Lade …</p></div>
{/if}

<style>
  .hero { width: 100%; max-height: 50vh; object-fit: cover; display: block; }
  h1 { margin: 8px 0; font-size: 1.7rem; }
  h2 { font-size: 1.25rem; margin: 28px 0 10px; }
  .meta { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .tag { font-size: 0.8rem; color: var(--muted); border: 1px solid var(--line); border-radius: 999px; padding: 1px 10px; }
  .times { display: flex; gap: 16px; flex-wrap: wrap; margin: 12px 0 4px; }
  .source { font-size: 0.9rem; overflow-wrap: anywhere; }
  .cook { width: 100%; margin: 16px 0; --h: 56px; min-height: 56px; font-size: 1.1rem; }
  .scale { display: flex; flex-direction: column; gap: 10px; }
  .scale-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
  .stepper { display: flex; align-items: center; gap: 12px; }
  .stepper b { min-width: 2.5ch; text-align: center; font-size: 1.2rem; }
  .stepper button { font-size: 1.4rem; }
  .form-inputs { display: flex; gap: 8px; align-items: center; }
  .form-inputs select { width: auto; }
  .unit { display: flex; align-items: center; gap: 6px; }
  .unit input { width: 76px; }
  .hint { margin: -4px 0 0; font-size: 0.85rem; }
  .factor { margin: 0; font-size: 0.9rem; color: var(--muted); display: flex; align-items: center; gap: 8px; }
  .link { min-height: 36px; padding: 0 8px; color: var(--accent); }
  .ingredients { list-style: none; padding: 0; margin: 0; }
  .ingredients li { border-bottom: 1px solid var(--line); }
  .ingredients label { display: grid; grid-template-columns: 28px minmax(80px, auto) 1fr; gap: 10px; align-items: center; min-height: 48px; }
  .ingredients input { width: 22px; height: 22px; min-height: 22px; }
  .ingredients .q { font-weight: 700; text-align: right; white-space: nowrap; }
  .done { opacity: 0.45; text-decoration: line-through; }
  .ware { font-size: 0.9rem; }
  .section { margin: 22px 0 8px; color: var(--accent); }
  .step { display: flex; gap: 14px; margin-bottom: 16px; }
  .step p { margin: 0; }
  .num {
    flex: none; width: 32px; height: 32px; border-radius: 50%; display: grid; place-items: center;
    background: var(--accent-soft); color: var(--accent); font-weight: 700; font-size: 0.9rem;
  }
  .note { background: var(--card-2); --r: 20px; padding: 12px 14px; margin: 0 0 16px; white-space: pre-line; }
  .photo-actions { margin-top: 32px; }
  .cam { width: 1.2em; height: 1.2em; fill: none; stroke: currentColor; stroke-width: 2; stroke-linejoin: round; }
  .originals { display: flex; gap: 10px; overflow-x: auto; }
  .originals img { height: 160px; width: auto; border-radius: 14px; display: block; }
  .pin { display: grid; place-items: center; color: var(--text); }
  .pin.on { color: var(--accent); background: var(--accent-soft); }
</style>
