<script>
  import Icon from '../components/Icon.svelte';
  import { getJson, sendJson } from '../lib/api.js';
  import { formToMeta, metaToForm, moveBlock, newBlock, withIds } from '../lib/editor.js';
  import { STATUS_LABELS } from '../lib/filter.js';
  import { recipeHash } from '../lib/routes.js';
  import { navigate } from '../lib/router.svelte.js';
  import BlockEditor from '../components/BlockEditor.svelte';
  import TagPicker from '../components/TagPicker.svelte';
  import { DISLIKED } from '../lib/filter.js';
  import TopBar from '../components/TopBar.svelte';

  let { slug = null, draft = null } = $props();

  let loaded = $state(false);
  let loadError = $state('');
  let saveError = $state('');
  let saving = $state(false);
  let dirty = $state(false);
  let raw = $state(false);
  let rawText = $state('');
  let form = $state(metaToForm({}));
  let blocks = $state(withIds([{ type: 'step', text: '' }]));
  let tagInfo = $state({ tag_groups: [], tags: [] });
  let draftInfo = $state(null);
  getJson('api/tags').then((t) => (tagInfo = t)).catch(() => {});

  const back = $derived(slug ? recipeHash(slug) : draft ? '#/capture' : '#/');
  const ORIGINS = { link: 'einem Link', text: 'deinem Text', photo: 'deinen Fotos' };
  const stepNumbers = $derived.by(() => {
    let n = 0;
    return blocks.map((b) => (b.type === 'step' ? ++n : 0));
  });

  async function loadDraft() {
    try {
      const data = await getJson(`api/drafts/${encodeURIComponent(draft)}`);
      draftInfo = data;
      rawText = data.source;
      if (data.metadata === null) {
        raw = true;
      } else {
        form = metaToForm(data.metadata);
        blocks = withIds(data.blocks.length ? data.blocks : [{ type: 'step', text: '' }]);
      }
      dirty = true;
      loaded = true;
    } catch (e) {
      loadError = e.message;
    }
  }

  async function load() {
    if (draft) return loadDraft();
    if (!slug) {
      loaded = true;
      return;
    }
    try {
      const data = await getJson(`api/recipes/${encodeURIComponent(slug)}/edit`);
      rawText = data.source;
      if (data.metadata === null) {
        raw = true;
        saveError = `Die Datei enthält einen Fehler und kann nur als Rohtext bearbeitet werden: ${data.error}`;
      } else {
        form = metaToForm(data.metadata);
        blocks = withIds(data.blocks.length ? data.blocks : [{ type: 'step', text: '' }]);
      }
      loaded = true;
    } catch (e) {
      loadError = e.message;
    }
  }

  function structured() {
    return { metadata: formToMeta(form), blocks: blocks.map(({ type, text }) => ({ type, text })) };
  }

  async function toggleRaw() {
    saveError = '';
    try {
      if (!raw) {
        rawText = (await sendJson('POST', 'api/cooklang/compose', structured())).source;
        raw = true;
      } else {
        const res = await sendJson('POST', 'api/cooklang/split', { text: rawText });
        form = metaToForm(res.metadata);
        blocks = withIds(res.blocks.length ? res.blocks : [{ type: 'step', text: '' }]);
        raw = false;
      }
    } catch (e) {
      saveError = e.message;
    }
  }

  async function save() {
    saving = true;
    saveError = '';
    try {
      const body = { ...(raw ? { source: rawText } : structured()), ...(draft ? { draft } : {}) };
      const res = slug
        ? await sendJson('PUT', `api/recipes/${encodeURIComponent(slug)}`, body)
        : await sendJson('POST', 'api/recipes', body);
      dirty = false;
      navigate(recipeHash(res.slug), { replace: true });
    } catch (e) {
      saveError = e.message;
    } finally {
      saving = false;
    }
  }

  async function cancel() {
    if (draft) {
      if (!confirm('Entwurf verwerfen?')) return;
      await sendJson('DELETE', `api/drafts/${encodeURIComponent(draft)}`).catch(() => {});
    } else if (dirty && !confirm('Änderungen verwerfen?')) return;
    navigate(back, { replace: true });
  }

  async function remove() {
    if (!confirm(`„${form.title || slug}“ wirklich löschen?\n\nDas Rezept wird in den Papierkorb des Add-ons verschoben.`)) return;
    try {
      await sendJson('DELETE', `api/recipes/${encodeURIComponent(slug)}`);
      navigate('#/', { replace: true });
    } catch (e) {
      saveError = e.message;
    }
  }

  function add(type) {
    blocks = [...blocks, newBlock(type)];
    dirty = true;
  }

  load();
</script>

<TopBar title={slug ? 'Rezept bearbeiten' : draft ? 'Entwurf prüfen' : 'Neues Rezept'}>
  <button class="ghost" onclick={cancel}>Abbrechen</button>
</TopBar>

<div class="page" oninput={() => (dirty = true)}>
  {#if loadError}
    <p class="error">{loadError}</p>
  {:else if !loaded}
    <p class="muted">Lade …</p>
  {:else}
    {#if draftInfo}
      <section class="card draft-info" aria-label="Entwurf">
        <p><b>Entwurf aus {ORIGINS[draftInfo.origin] ?? 'der Erfassung'}.</b> Bitte Titel, Mengen und Schritte prüfen – erst mit „Speichern“ kommt das Rezept ins Kochbuch.</p>
        {#each draftInfo.hints as hint}<p class="hint"><Icon name="warning" /> {hint}</p>{/each}
        {#if draftInfo.originals || draftInfo.has_photo}
          <div class="draft-images">
            {#each Array.from({ length: draftInfo.originals }, (_, i) => i + 1) as n}
              <a href={`api/drafts/${draftInfo.id}/original-${n}.jpg`} target="_blank" rel="noopener">
                <img src={`api/drafts/${draftInfo.id}/original-${n}.jpg`} alt="Vorlage Seite {n}" />
              </a>
            {/each}
            {#if draftInfo.has_photo}<img src={`api/drafts/${draftInfo.id}/photo.jpg`} alt="Foto des Gerichts" />{/if}
          </div>
          {#if draftInfo.originals}<p class="muted small">Zum Vergleichen die Vorlage antippen.</p>{/if}
        {/if}
      </section>
    {/if}

    <div class="mode">
      <div class="segmented">
        <button class:active={!raw} onclick={() => raw && toggleRaw()}>Formular</button>
        <button class:active={raw} onclick={() => !raw && toggleRaw()}>Rohtext</button>
      </div>
    </div>

    {#if raw}
      <p class="muted small">Cooklang-Rohtext. Zutaten: <code>@Mehl{'{'}200%g{'}'}</code>, Zeiten: <code>~{'{'}20%Minuten{'}'}</code>, Utensilien: <code>#Pfanne{'{}'}</code>.</p>
      <textarea class="raw" bind:value={rawText} spellcheck="false"></textarea>
    {:else}
      <section class="card">
        <label class="field"><span>Titel</span><input bind:value={form.title} placeholder="z. B. Omas Apfelkuchen" /></label>
        <div class="row">
          <label class="field"><span>Status</span>
            <select bind:value={form.status}>
              {#each Object.entries(STATUS_LABELS) as [k, label]}<option value={k}>{label}</option>{/each}
            </select>
          </label>
          <label class="field"><span>Portionen</span><input bind:value={form.servings} placeholder="4" /></label>
        </div>
        <div class="field">
          <span class="field-label">Tags</span>
          <TagPicker bind:selected={form.tags} groups={tagInfo.tag_groups} known={[...tagInfo.tags, DISLIKED]} />
        </div>
        <div class="row">
          <label class="field"><span>Arbeitszeit</span><input bind:value={form.active} placeholder="20 min" /></label>
          <label class="field"><span>Koch-/Backzeit</span><input bind:value={form.cook} placeholder="45 min" /></label>
        </div>
        <label class="field"><span>Gesamtzeit (nur nötig, wenn mehr als beides zusammen, z. B. Ruhen über Nacht)</span><input bind:value={form.total} placeholder="leer = Arbeits- + Koch-/Backzeit" /></label>
        <label class="field"><span>Backform (optional, für Umrechnung)</span><input bind:value={form.form} placeholder="rund 26 oder eckig 20x30" /></label>
        <label class="field"><span>Quelle</span><input bind:value={form.source} placeholder="Link, Buch oder Person" /></label>
      </section>

      <h2>Zubereitung</h2>
      {#each blocks as block, i (block.id)}
        <BlockEditor
          bind:block={blocks[i]}
          number={stepNumbers[i]}
          first={i === 0}
          last={i === blocks.length - 1}
          onmove={(d) => { blocks = moveBlock(blocks, i, d); dirty = true; }}
          onremove={() => { blocks = blocks.filter((_, j) => j !== i); dirty = true; }}
          onchange={() => (dirty = true)}
        />
      {/each}
      <div class="actions left">
        <button onclick={() => add('step')}>+ Schritt</button>
        <button onclick={() => add('section')}>+ Abschnitt</button>
        <button onclick={() => add('note')}>+ Notiz</button>
      </div>
    {/if}

    {#if saveError}<p class="error">{saveError}</p>{/if}

    <div class="save-bar">
      {#if slug}<button class="danger" onclick={remove}>Löschen</button>{/if}
      <button class="primary" onclick={save} disabled={saving}>{saving ? 'Speichere …' : 'Speichern'}</button>
    </div>
  {/if}
</div>

<style>
  .field-label { display: block; font-size: 0.85rem; color: var(--muted); margin-bottom: 4px; }
  .field { margin-bottom: 12px; }
  .mode { display: flex; justify-content: center; margin-bottom: 14px; }
  h2 { font-size: 1.2rem; margin: 24px 0 10px; }
  .small { font-size: 0.85rem; }
  .raw { min-height: 60vh; font-family: ui-monospace, Menlo, Consolas, monospace; font-size: 15px; }
  .left { justify-content: flex-start; }
  .save-bar {
    position: sticky; bottom: 0; display: flex; gap: 10px; justify-content: flex-end;
    padding: 12px 0 calc(12px + env(safe-area-inset-bottom)); margin-top: 20px;
    background: linear-gradient(transparent, var(--bg) 30%);
  }
  .save-bar .primary { min-width: 140px; }
  .draft-info { margin-bottom: 14px; background: var(--accent-soft); }
  .draft-info p { margin: 0 0 8px; }
  .draft-info .hint { color: var(--bad); }
  .draft-images { display: flex; gap: 8px; overflow-x: auto; }
  .draft-images img { height: 120px; width: auto; border-radius: 12px; display: block; }
</style>
