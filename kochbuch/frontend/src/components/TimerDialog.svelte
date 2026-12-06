<script>
  import { timerToken } from '../lib/editor.js';

  let { onsave } = $props();
  let dlg;
  let f = $state({ name: '', amount: '', unit: 'Minuten' });

  export function open() {
    f = { name: '', amount: '', unit: 'Minuten' };
    dlg.showModal();
  }

  function submit(e) {
    e.preventDefault();
    if (!String(f.amount).trim()) return;
    dlg.close();
    onsave(timerToken(f.name, f.amount, f.unit));
  }
</script>

<dialog bind:this={dlg}>
  <form onsubmit={submit}>
    <h2>Zeit einfügen</h2>
    <div class="row">
      <label class="field"><span>Dauer</span><input bind:value={f.amount} inputmode="decimal" required placeholder="20" /></label>
      <label class="field"><span>Einheit</span>
        <select bind:value={f.unit}><option>Minuten</option><option>Stunden</option><option>Sekunden</option></select>
      </label>
    </div>
    <label class="field"><span>Name (optional)</span><input bind:value={f.name} placeholder="z. B. Teig ruhen" /></label>
    <div class="actions">
      <button type="button" onclick={() => dlg.close()}>Abbrechen</button>
      <button class="primary" type="submit">Einfügen</button>
    </div>
  </form>
</dialog>

<style>h2 { margin-top: 0; }</style>
