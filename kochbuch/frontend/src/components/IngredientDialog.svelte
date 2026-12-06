<script>
  // Dialog to add or edit one ingredient. Calls onsave({name, amount, unit, note, fixed, optional}).
  let { onsave, onremove = null } = $props();

  const UNITS = ['g', 'kg', 'ml', 'l', 'EL', 'TL', 'Prise', 'Stück', 'Pck.', 'Bund', 'Dose', 'Zehe', 'Scheibe', 'Msp.', 'Becher'];
  let dlg;
  let editing = $state(false);
  let f = $state({ name: '', amount: '', unit: '', note: '', fixed: false, optional: false });

  export function open(item = null) {
    editing = !!item;
    f = item
      ? { name: item.name, amount: item.amount_text ?? '', unit: item.unit ?? '', note: item.note ?? '',
          fixed: !!item.fixed, optional: !!item.optional }
      : { name: '', amount: '', unit: '', note: '', fixed: false, optional: false };
    dlg.showModal();
  }

  function submit(e) {
    e.preventDefault();
    if (!f.name.trim()) return;
    dlg.close();
    onsave({ ...f });
  }
</script>

<dialog bind:this={dlg}>
  <form onsubmit={submit}>
    <h2>{editing ? 'Zutat ändern' : 'Zutat einfügen'}</h2>
    <label class="field"><span>Zutat</span><input bind:value={f.name} required placeholder="z. B. Mehl" /></label>
    <div class="row">
      <label class="field"><span>Menge</span><input bind:value={f.amount} inputmode="decimal" placeholder="z. B. 200 oder 1/2" /></label>
      <label class="field"><span>Einheit</span><input bind:value={f.unit} list="units" placeholder="g" /></label>
    </div>
    <datalist id="units">{#each UNITS as u}<option value={u}></option>{/each}</datalist>
    <label class="field"><span>Hinweis (optional)</span><input bind:value={f.note} placeholder="z. B. gewürfelt" /></label>
    <label class="check"><input type="checkbox" bind:checked={f.fixed} /> Menge beim Skalieren nicht ändern</label>
    <label class="check"><input type="checkbox" bind:checked={f.optional} /> Optional</label>
    <div class="actions">
      {#if editing && onremove}
        <button type="button" class="danger" onclick={() => { dlg.close(); onremove(); }}>Markierung entfernen</button>
      {/if}
      <button type="button" onclick={() => dlg.close()}>Abbrechen</button>
      <button class="primary" type="submit">{editing ? 'Übernehmen' : 'Einfügen'}</button>
    </div>
  </form>
</dialog>

<style>
  h2 { margin-top: 0; }
  .check { display: flex; align-items: center; gap: 10px; min-height: 40px; }
  .check input { width: 22px; min-height: 22px; height: 22px; }
</style>
