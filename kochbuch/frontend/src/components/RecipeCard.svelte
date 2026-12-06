<script>
  import { photoUrl } from '../lib/api.js';
  import { STATUS_LABELS, formatMinutes } from '../lib/filter.js';
  import { recipeHash } from '../lib/routes.js';

  let { recipe } = $props();
  const img = $derived(photoUrl(recipe.slug, recipe.photo_version, 'thumb'));
  const hue = $derived([...recipe.title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7));
</script>

<a class="card-link" href={recipeHash(recipe.slug)}>
  <div class="photo" style:--hue={hue}>
    {#if img}<img src={img} alt="" loading="lazy" />{:else}<span aria-hidden="true">🍲</span>{/if}
  </div>
  <div class="body">
    <h3>{recipe.title}</h3>
    {#if recipe.error}<p class="error small">Fehler in der Datei</p>{/if}
    <div class="meta">
      <span class="badge s-{recipe.status}">{STATUS_LABELS[recipe.status] ?? recipe.status}</span>
      {#if recipe.active_minutes || recipe.total_minutes}
        <span class="times">
          {#if recipe.active_minutes}<span title="Arbeitszeit">👐 {formatMinutes(recipe.active_minutes)}</span>{/if}
          {#if recipe.total_minutes}<span title="Gesamtzeit">⏱ {formatMinutes(recipe.total_minutes)}</span>{/if}
        </span>
      {/if}
    </div>
  </div>
</a>

<style>
  .card-link {
    display: flex; flex-direction: column; text-decoration: none; color: inherit;
    background: var(--card); border-radius: var(--radius); overflow: hidden;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.08);
  }
  .photo {
    aspect-ratio: 4 / 3; display: grid; place-items: center; font-size: 3rem;
    background: linear-gradient(135deg, hsl(var(--hue) 60% 80%), hsl(calc(var(--hue) + 40) 60% 65%));
  }
  .photo img { width: 100%; height: 100%; object-fit: cover; }
  .body { padding: 10px 12px 12px; }
  h3 { margin: 0 0 6px; font-size: 1rem; }
  .meta { display: flex; flex-wrap: wrap; gap: 6px 10px; align-items: center; font-size: 0.8rem; color: var(--muted); }
  .times { display: flex; gap: 4px 10px; flex-wrap: wrap; }
  .times span { white-space: nowrap; }
  .small { font-size: 0.8rem; margin: 0 0 4px; }
</style>
