<script>
  // Grouped tag checkboxes for the editor, plus free input for other tags.
  import { groupTags } from '../lib/filter.js';
  import { parseTagInput } from '../lib/editor.js';

  let { selected = $bindable([]), groups = [], known = [] } = $props();
  let extra = $state('');

  // all configured tags, plus tags used elsewhere or on this recipe ("Weitere")
  const view = $derived(groupTags(groups, [...new Set([...known, ...selected])], { includeUnused: true }));

  function toggle(tag) {
    selected = selected.includes(tag) ? selected.filter((t) => t !== tag) : [...selected, tag];
  }

  function addExtra() {
    const add = parseTagInput(extra).filter((t) => !selected.includes(t));
    if (add.length) selected = [...selected, ...add];
    extra = '';
  }
</script>

<div class="picker">
  {#each view as group (group.name)}
    <fieldset>
      <legend>{group.name}</legend>
      <div class="checks">
        {#each group.tags as t (t)}
          <label class="check">
            <input type="checkbox" checked={selected.includes(t)} onchange={() => toggle(t)} />
            <span>{t}</span>
          </label>
        {/each}
      </div>
    </fieldset>
  {/each}
  <div class="extra">
    <input bind:value={extra} placeholder="Weitere Tags, mit Komma getrennt" aria-label="Weitere Tags"
      onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), addExtra())} onblur={addExtra} />
  </div>
</div>

<style>
  fieldset { border: 0; padding: 0; margin: 0 0 8px; }
  legend { font-weight: 600; font-size: 0.85rem; color: var(--muted); padding: 0; margin-bottom: 2px; }
  .checks { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 0 12px; }
  .check { display: flex; align-items: center; gap: 10px; min-height: 40px; cursor: pointer; }
  .check input { width: 22px; height: 22px; min-height: 22px; flex: none; accent-color: var(--accent); }
  .extra { margin-top: 4px; }
</style>
