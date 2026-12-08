// Pure helpers for the structured recipe editor.

// Cooklang canonical time keys; older aliases are read and dropped on save.
const KNOWN = ['title', 'status', 'tags', 'servings', 'form', 'prep time', 'cook time', 'time required',
  'active time', 'total time', 'source'];

export function metaToForm(meta = {}) {
  const extra = {};
  for (const [k, v] of Object.entries(meta || {})) if (!KNOWN.includes(k)) extra[k] = v;
  const tags = meta?.tags;
  return {
    title: meta?.title ?? '',
    status: meta?.status ?? 'gesammelt',
    tags: Array.isArray(tags) ? tags.map(String) : String(tags ?? '').split(',').map((t) => t.trim()).filter(Boolean),
    servings: meta?.servings ?? '',
    form: meta?.form ?? '',
    active: meta?.['prep time'] ?? meta?.['active time'] ?? '',
    cook: meta?.['cook time'] ?? '',
    total: meta?.['time required'] ?? meta?.['total time'] ?? '',
    source: meta?.source ?? '',
    extra,
  };
}

export function formToMeta(f) {
  const servings = String(f.servings ?? '').trim();
  return {
    ...f.extra,
    title: String(f.title).trim(),
    status: f.status || 'gesammelt',
    tags: [...new Set((f.tags || []).map((t) => String(t).trim()).filter(Boolean))],
    servings: /^\d+$/.test(servings) ? Number(servings) : servings,
    form: String(f.form ?? '').trim(),
    'prep time': String(f.active ?? '').trim(),
    'cook time': String(f.cook ?? '').trim(),
    'time required': String(f.total ?? '').trim(),
    source: String(f.source ?? '').trim(),
  };
}

/** Split "a, b ,c" into tags. */
export function parseTagInput(text) {
  return String(text || '').split(',').map((t) => t.trim()).filter(Boolean);
}

/** Insert `token` into `text` at `pos`, adding spaces where needed. */
export function insertAt(text, pos, token) {
  const p = Math.max(0, Math.min(pos ?? text.length, text.length));
  const before = text.slice(0, p);
  const after = text.slice(p);
  const pre = before && !/\s$/.test(before) ? ' ' : '';
  const post = after && !/^[\s.,;:!?)]/.test(after) ? ' ' : '';
  return { text: before + pre + token + post + after, cursor: (before + pre + token).length };
}

export function replaceSpan(text, start, end, replacement) {
  return text.slice(0, start) + replacement + text.slice(end);
}

export function timerToken(name, amount, unit) {
  const clean = String(name || '').replace(/[@#~{}\n]/g, '').trim();
  return `~${clean}{${String(amount).trim()}%${unit}}`;
}

let nextId = 1;
export function withIds(blocks) {
  return blocks.map((b) => ({ ...b, id: nextId++ }));
}
export function newBlock(type = 'step') {
  return { type, text: '', id: nextId++ };
}

export function moveBlock(blocks, index, delta) {
  const j = index + delta;
  if (j < 0 || j >= blocks.length) return blocks;
  const copy = [...blocks];
  [copy[index], copy[j]] = [copy[j], copy[index]];
  return copy;
}
