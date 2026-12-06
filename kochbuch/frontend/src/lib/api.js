// Relative URLs only: under ingress the page lives at
// /api/hassio_ingress/<token>/, so "api/health" resolves inside that prefix.
export function apiUrl(path) {
  return path.replace(/^\/+/, '');
}

async function handle(res) {
  if (res.ok) return res.status === 204 ? null : res.json();
  let message = `HTTP ${res.status}`;
  try {
    const body = await res.json();
    if (typeof body.detail === 'string') message = body.detail;
    else if (Array.isArray(body.detail)) message = body.detail.map((d) => d.msg).join(', ');
  } catch {
    /* not JSON */
  }
  throw new Error(message);
}

export async function getJson(path, fetchImpl = fetch) {
  return handle(await fetchImpl(apiUrl(path), { headers: { Accept: 'application/json' } }));
}

export async function sendJson(method, path, body, fetchImpl = fetch) {
  return handle(
    await fetchImpl(apiUrl(path), {
      method,
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    }),
  );
}

export async function uploadFile(path, file, fetchImpl = fetch) {
  const form = new FormData();
  form.append('file', file);
  return handle(await fetchImpl(apiUrl(path), { method: 'POST', body: form }));
}

export function photoUrl(slug, version, size = 'full') {
  if (!version) return null;
  return apiUrl(`api/recipes/${encodeURIComponent(slug)}/photo?size=${size}&v=${version}`);
}

export function query(params) {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') q.set(k, v);
  const s = q.toString();
  return s ? `?${s}` : '';
}
