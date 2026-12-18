<script>
  import Icon from './Icon.svelte';
  import { photoUrl } from '../lib/api.js';
  import { STATUS_LABELS, formatMinutes } from '../lib/filter.js';
  import { recipeHash } from '../lib/routes.js';

  let { recipe, pinned = false, hint = '', missing = [] } = $props();
  const img = $derived(photoUrl(recipe.slug, recipe.photo_version, 'thumb'));
  const hue = $derived([...recipe.title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7));
</script>

<a class="card-link sq-card" href={recipeHash(recipe.slug)}>
  <div class="photo" style:--hue={hue}>
    {#if img}<img src={img} alt="" loading="lazy" />{:else}<span class="placeholder"><Icon name="pot" /></span>{/if}
    {#if pinned}<span class="pin-mark" title="Angepinnt"><Icon name="pin" filled /><span class="sr">angepinnt</span></span>{/if}
  </div>
  <div class="body">
    <h3>{recipe.title}</h3>
    {#if hint}<p class="hint"><Icon name="check" /> {hint}</p>{/if}
    {#if missing.length}<p class="miss"><Icon name="x" /> nicht: {missing.join(', ')}</p>{/if}
    {#if recipe.error}<p class="error small">Fehler in der Datei</p>{/if}
    <div class="meta">
      <span class="badge s-{recipe.status}">{STATUS_LABELS[recipe.status] ?? recipe.status}</span>
      {#if recipe.active_minutes || recipe.total_minutes}
        <span class="times">
          {#if recipe.active_minutes}<span title="Arbeitszeit"><Icon name="hand" /> {formatMinutes(recipe.active_minutes)}</span>{/if}
          {#if recipe.total_minutes}<span title="Gesamtzeit"><Icon name="clock" /> {formatMinutes(recipe.total_minutes)}</span>{/if}
        </span>
      {/if}
    </div>
  </div>
</a>

<style>
  .placeholder { --icon-stroke: 1.5; color: #1f1b16; opacity: 0.55; }
  .card-link {
    display: flex; flex-direction: column; text-decoration: none; color: inherit;
    background: var(--card); overflow: hidden;
  }
  .photo {
    aspect-ratio: 4 / 3; display: grid; place-items: center; font-size: 3rem;
    background: linear-gradient(135deg, hsl(var(--hue) 60% 80%), hsl(calc(var(--hue) + 40) 60% 65%));
  }
  .photo { position: relative; }
  .pin-mark {
    position: absolute; top: 8px; right: 8px; width: 32px; height: 32px; border-radius: 50%;
    display: grid; place-items: center; font-size: 1rem; background: color-mix(in srgb, var(--card) 85%, transparent);
  }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .photo img { width: 100%; height: 100%; object-fit: cover; }
  .body { padding: 10px 12px 12px; }
  h3 { margin: 0 0 6px; font-size: 1rem; }
  .meta { display: flex; flex-wrap: wrap; gap: 6px 10px; align-items: center; font-size: 0.8rem; color: var(--muted); }
  .times { display: flex; gap: 4px 10px; flex-wrap: wrap; }
  .times span { white-space: nowrap; }
  .hint { margin: 0 0 6px; font-size: 0.8rem; font-weight: 600; color: var(--accent); }
  .miss { margin: 0 0 6px; font-size: 0.8rem; font-weight: 600; color: var(--bad); }
  .small { font-size: 0.8rem; margin: 0 0 4px; }
</style>
