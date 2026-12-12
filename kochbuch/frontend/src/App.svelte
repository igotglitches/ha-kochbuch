<script>
  import { router } from './lib/router.svelte.js';
  import Browse from './views/Browse.svelte';
  import Capture from './views/Capture.svelte';
  import Cook from './views/Cook.svelte';
  import Editor from './views/Editor.svelte';
  import Import from './views/Import.svelte';
  import Info from './views/Info.svelte';
  import Recipe from './views/Recipe.svelte';
  import Shopping from './views/Shopping.svelte';

  const route = $derived(router.route);
</script>

{#if route.name === 'browse'}
  <Browse />
{:else if route.name === 'recipe'}
  {#key route.slug}<Recipe slug={route.slug} params={route.params} />{/key}
{:else if route.name === 'edit'}
  {#key route.slug + (route.params.draft ?? '')}<Editor slug={route.slug} draft={route.params.draft ?? null} />{/key}
{:else if route.name === 'cook'}
  {#key route.slug}<Cook slug={route.slug} params={route.params} />{/key}
{:else if route.name === 'info'}
  <Info />
{:else if route.name === 'shopping'}
  <Shopping />
{:else if route.name === 'capture'}
  <Capture />
{:else if route.name === 'import'}
  <Import />
{:else}
  <div class="page">
    <h1>Seite nicht gefunden</h1>
    <a class="btn primary" href="#/">Zur Übersicht</a>
  </div>
{/if}
