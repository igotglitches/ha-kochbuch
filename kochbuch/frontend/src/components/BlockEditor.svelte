<script>
  import Icon from './Icon.svelte';
  import { sendJson } from '../lib/api.js';
  import { insertAt, replaceSpan } from '../lib/editor.js';
  import IngredientDialog from './IngredientDialog.svelte';
  import StepText from './StepText.svelte';
  import TimerDialog from './TimerDialog.svelte';

  let { block = $bindable(), number = 0, first = false, last = false, onmove, onremove, onchange } = $props();

  let ta = $state();
  let cursor = $state(null);
  let items = $state([]);
  let previewFor = $state(null);
  let editing = null;
  let ingDialog;
  let timerDialog;

  const TYPES = { step: 'Schritt', section: 'Abschnitt', note: 'Notiz' };

  // live preview of a step, debounced; offsets are only trusted while fresh
  $effect(() => {
    const text = block.text;
    if (block.type !== 'step') return;
    const t = setTimeout(async () => {
      try {
        const res = await sendJson('POST', 'api/cooklang/preview', { text });
        if (text === block.text) {
          items = res.items;
          previewFor = text;
        }
      } catch {
        /* preview is best effort */
      }
    }, 250);
    return () => clearTimeout(t);
  });

  $effect(() => {
    block.text;
    if (ta) grow();
  });

  function grow() {
    ta.style.height = 'auto';
    ta.style.height = `${ta.scrollHeight + 2}px`;
  }

  function rememberCursor() {
    if (ta) cursor = ta.selectionStart;
  }

  function setText(text, newCursor) {
    block.text = text;
    onchange?.();
    if (newCursor !== undefined && ta) {
      requestAnimationFrame(() => {
        ta.focus();
        ta.setSelectionRange(newCursor, newCursor);
        cursor = newCursor;
      });
    }
  }

  function addIngredient() {
    editing = null;
    ingDialog.open();
  }

  function editIngredient(item) {
    if (previewFor !== block.text) return;
    editing = item;
    ingDialog.open(item);
  }

  async function saveIngredient(f) {
    const { token } = await sendJson('POST', 'api/cooklang/ingredient', f);
    if (editing) {
      setText(replaceSpan(block.text, editing.start, editing.end, token));
      editing = null;
    } else {
      const r = insertAt(block.text, cursor ?? block.text.length, token);
      setText(r.text, r.cursor);
    }
  }

  function removeIngredientMarkup() {
    if (!editing) return;
    setText(replaceSpan(block.text, editing.start, editing.end, editing.name));
    editing = null;
  }

  function insertTimer(token) {
    const r = insertAt(block.text, cursor ?? block.text.length, token);
    setText(r.text, r.cursor);
  }
</script>

<div class="block card" class:section={block.type === 'section'} class:note={block.type === 'note'}>
  <div class="head">
    <select bind:value={block.type} onchange={() => onchange?.()} aria-label="Art des Blocks">
      {#each Object.entries(TYPES) as [k, label]}<option value={k}>{label}{k === 'step' && number ? ` ${number}` : ''}</option>{/each}
    </select>
    <div class="tools">
      <button class="icon" onclick={() => onmove(-1)} disabled={first} aria-label="Nach oben"><Icon name="up" /></button>
      <button class="icon" onclick={() => onmove(1)} disabled={last} aria-label="Nach unten"><Icon name="down" /></button>
      <button class="icon" onclick={onremove} aria-label="Block löschen"><Icon name="trash" /></button>
    </div>
  </div>

  {#if block.type === 'section'}
    <input bind:value={block.text} placeholder="Name des Abschnitts, z. B. Teig" />
  {:else}
    <textarea
      bind:this={ta}
      bind:value={block.text}
      rows="3"
      placeholder={block.type === 'note' ? 'Tipp oder Hinweis …' : 'Was ist zu tun? Zutaten mit „+ Zutat“ einfügen.'}
      onkeyup={rememberCursor}
      onclick={rememberCursor}
      onselect={rememberCursor}
      onblur={rememberCursor}
    ></textarea>
  {/if}

  {#if block.type === 'step'}
    <div class="actions left">
      <button type="button" onclick={addIngredient}>+ Zutat</button>
      <button type="button" onclick={() => timerDialog.open()}>+ Zeit</button>
    </div>
    {#if block.text.trim()}
      <div class="preview sq">
        <span class="label">Vorschau – tippe auf eine Zutat, um sie zu ändern</span>
        <p><StepText {items} onIngredient={editIngredient} /></p>
      </div>
    {/if}
  {/if}
</div>

<IngredientDialog bind:this={ingDialog} onsave={saveIngredient} onremove={removeIngredientMarkup} />
<TimerDialog bind:this={timerDialog} onsave={insertTimer} />

<style>
  .block { margin-bottom: 12px; }
  .block.section { background: var(--accent-soft); }
  .block.note { background: var(--card-2); }
  .head { display: flex; gap: 8px; align-items: center; margin-bottom: 8px; }
  .head select { width: auto; font-weight: 600; }
  .tools { margin-left: auto; display: flex; gap: 6px; }
  .note .tools button { background: var(--card); }
  .left { justify-content: flex-start; margin-top: 8px; }
  .preview { margin-top: 10px; padding: 10px 14px; --r: 20px; background: var(--bg); }
  .preview p { margin: 4px 0 0; line-height: 1.7; }
  .label { font-size: 0.75rem; color: var(--muted); }
</style>
