<script>
  import Icon from '../components/Icon.svelte';
  import { getJson, query } from '../lib/api.js';
  import { recipeHash } from '../lib/routes.js';
  import { navigate } from '../lib/router.svelte.js';
  import StepText from '../components/StepText.svelte';

  let { slug, params } = $props();

  let recipe = $state(null);
  let error = $state('');
  // svelte-ignore state_referenced_locally
  let index = $state(Number(sessionStorage.getItem(`cook-step-${slug}`) || 0));
  let big = $state(localStorage.getItem('cook-big') === '1');

  const scaleParams = $derived({ servings: params.servings, form: params.form, units: params.units });
  const steps = $derived(recipe ? recipe.blocks.filter((b) => b.type === 'step') : []);
  const step = $derived(steps[Math.min(index, steps.length - 1)]);
  const stepIngredients = $derived(step ? step.items.filter((i) => i.type === 'ingredient' && !i.hidden) : []);
  const finished = $derived(steps.length > 0 && index >= steps.length);

  $effect(() => {
    getJson(`api/recipes/${encodeURIComponent(slug)}${query(scaleParams)}`)
      .then((r) => {
        recipe = r;
        const n = r.blocks.filter((b) => b.type === 'step').length;
        if (index > n) index = 0;
      })
      .catch((e) => (error = e.message));
  });

  $effect(() => {
    sessionStorage.setItem(`cook-step-${slug}`, String(index));
  });
  $effect(() => {
    localStorage.setItem('cook-big', big ? '1' : '0');
  });

  function go(delta) {
    index = Math.max(0, Math.min(steps.length, index + delta));
  }

  function exit() {
    sessionStorage.removeItem(`cook-step-${slug}`);
    navigate(recipeHash(slug, '', scaleParams));
  }

  function onKey(e) {
    if (e.key === 'ArrowRight' || e.key === ' ') { e.preventDefault(); go(1); }
    if (e.key === 'ArrowLeft') go(-1);
    if (e.key === 'Escape') exit();
  }

  let touchX = null;
  let touchY = null;
  function touchStart(e) {
    touchX = e.touches[0].clientX;
    touchY = e.touches[0].clientY;
  }
  function touchEnd(e) {
    if (touchX === null) return;
    const dx = e.changedTouches[0].clientX - touchX;
    const dy = e.changedTouches[0].clientY - touchY;
    if (Math.abs(dx) > 60 && Math.abs(dx) > Math.abs(dy) * 1.5) go(dx < 0 ? 1 : -1);
    touchX = null;
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="cook" class:big role="region" aria-label="Kochmodus" ontouchstart={touchStart} ontouchend={touchEnd}>
  <header>
    <button class="ghost" onclick={exit} aria-label="Kochmodus beenden"><Icon name="x" /></button>
    <div class="title">
      <div class="name">{recipe?.title ?? ''}</div>
      {#if steps.length && !finished}<div class="muted">Schritt {index + 1} von {steps.length}{step?.section ? ` · ${step.section}` : ''}</div>{/if}
    </div>
    <button class="ghost" onclick={() => (big = !big)} aria-label="Schriftgröße">{big ? 'A−' : 'A+'}</button>
  </header>
  <div class="progress"><div style:width="{steps.length ? (Math.min(index + 1, steps.length) / steps.length) * 100 : 0}%"></div></div>

  <main>
    {#if error}
      <p class="error">{error}</p>
    {:else if !recipe}
      <p class="muted">Lade …</p>
    {:else if steps.length === 0}
      <p>Dieses Rezept hat noch keine Schritte.</p>
    {:else if finished}
      <div class="done">
        <div class="emoji"><Icon name="done" /></div>
        <h2>Fertig! Guten Appetit.</h2>
        <p class="muted">Notizen, Bewertung und Kochprotokoll kommen in einer späteren Version.</p>
      </div>
    {:else}
      {#if stepIngredients.length}
        <ul class="ings sq-card">
          {#each stepIngredients as ing}
            <li><b>{ing.quantity}</b> {ing.name}{#if ing.note}<span class="muted">, {ing.note}</span>{/if}</li>
          {/each}
        </ul>
      {/if}
      <p class="text"><StepText items={step.items} /></p>
    {/if}
  </main>

  <footer>
    {#if finished}
      <button onclick={() => go(-1)}><Icon name="left" /> Zurück</button>
      <button class="primary" onclick={exit}>Beenden</button>
    {:else}
      <button onclick={() => go(-1)} disabled={index === 0}><Icon name="left" /> Zurück</button>
      <button class="primary" onclick={() => go(1)} disabled={!steps.length}>
        {#if index === steps.length - 1}Fertig{:else}Weiter <Icon name="right" />{/if}
      </button>
    {/if}
  </footer>
</div>

<style>
  .cook {
    position: fixed; inset: 0; display: flex; flex-direction: column; background: var(--bg);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
    --step-size: 1.45rem;
  }
  .cook.big { --step-size: 1.9rem; }
  header { display: flex; align-items: center; gap: 8px; padding: 8px 8px 6px; }
  header button { font-size: 1.3rem; width: 52px; padding: 0; }
  .title { flex: 1; text-align: center; min-width: 0; }
  .name { font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .title .muted { font-size: 0.85rem; }
  .progress { height: 4px; background: var(--line); }
  .progress div { height: 100%; background: var(--accent); transition: width 0.2s; }
  main { flex: 1; overflow-y: auto; padding: 20px 20px 12px; max-width: 820px; width: 100%; margin: 0 auto; }
  .ings {
    list-style: none; padding: 12px 16px; margin: 0 0 20px; background: var(--card);
    font-size: calc(var(--step-size) * 0.72);
  }
  .ings li { padding: 4px 0; }
  .ings b { color: var(--accent); }
  .text { font-size: var(--step-size); line-height: 1.5; margin: 0; }
  footer { display: flex; gap: 12px; padding: 12px 16px 16px; max-width: 820px; width: 100%; margin: 0 auto; }
  footer button { flex: 1; --h: 64px; min-height: 64px; font-size: 1.15rem; }
  .done { text-align: center; margin-top: 10vh; }
  .emoji { font-size: 4rem; --icon-stroke: 1.5; color: var(--ok); }
</style>
