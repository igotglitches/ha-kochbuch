// Hash routing keeps every URL relative to the ingress page itself.

export function parseHash(hash) {
  const h = (hash || '').replace(/^#/, '') || '/';
  const [path, qs = ''] = h.split('?');
  const params = Object.fromEntries(new URLSearchParams(qs));
  const parts = path.split('/').filter(Boolean).map(decodeURIComponent);
  if (parts.length === 0) return { name: 'browse', params };
  if (parts[0] === 'new' && parts.length === 1) return { name: 'edit', slug: null, params };
  if (parts[0] === 'info' && parts.length === 1) return { name: 'info', params };
  if (parts[0] === 'import' && parts.length === 1) return { name: 'import', params };
  if (parts[0] === 'capture' && parts.length === 1) return { name: 'capture', params };
  if (parts[0] === 'shopping' && parts.length === 1) return { name: 'shopping', params };
  if (parts[0] === 'r' && parts[1] && parts.length <= 3) {
    const slug = parts[1];
    if (parts.length === 2) return { name: 'recipe', slug, params };
    if (parts[2] === 'edit') return { name: 'edit', slug, params };
    if (parts[2] === 'cook') return { name: 'cook', slug, params };
  }
  return { name: 'notfound', params };
}

export function recipeHash(slug, sub = '', params = {}) {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') q.set(k, v);
  const s = q.toString();
  return `#/r/${encodeURIComponent(slug)}${sub ? `/${sub}` : ''}${s ? `?${s}` : ''}`;
}
