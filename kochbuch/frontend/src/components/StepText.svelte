<script>
  import Icon from './Icon.svelte';
  // Renders parsed step items. Quantities appear inline ("250 g Mehl").
  let { items = [], onIngredient = null } = $props();

  const qty = (item) => item.quantity ?? [item.amount_text, item.unit].filter(Boolean).join(' ');
</script>

{#each items as item, i (i)}
  {#if item.type === 'text'}
    {item.value}
  {:else if item.type === 'ingredient'}
    {#if onIngredient}
      <button type="button" class="ing editable" onclick={() => onIngredient(item)}>
        {#if qty(item)}<span class="qty">{qty(item)}</span>{' '}{/if}{item.name}
      </button>
    {:else}
      <span class="ing">{#if qty(item)}<span class="qty">{qty(item)}</span>{' '}{/if}{item.name}</span>
    {/if}
  {:else if item.type === 'cookware'}
    <span class="ware">{item.name}</span>
  {:else if item.type === 'timer'}
    <span class="timer"><Icon name="clock" /> {qty(item)}{item.name ? ` (${item.name})` : ''}</span>
  {/if}
{/each}

<style>
  .ing { font-weight: 600; }
  .editable {
    font: inherit; font-weight: 600; min-height: 0; padding: 0 4px; border-radius: 6px;
    background: var(--accent-soft); color: inherit; display: inline; text-align: left;
  }
  .ware { text-decoration: underline dotted var(--muted); text-underline-offset: 3px; }
  .timer {
    white-space: nowrap; font-weight: 600; background: var(--card-2);
    padding: 0 6px; border-radius: 6px;
  }
</style>
