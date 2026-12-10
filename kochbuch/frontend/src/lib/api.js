// Relative URLs only: under ingress the page lives at
// /api/hassio_ingress/<token>/, so "api/health" resolves inside that prefix.
export function apiUrl(path) {
  return path.replace(/^\/+/, '');
}

export const SESSION_EXPIRED =
  'Die Verbindung zu Home Assistant ist abgelaufen. Bitte das Kochbuch in der Seitenleiste neu öffnen – nichts ist verloren, solange du diese Seite offen lässt.';

// Home Assistant answers 401 when the ingress session has expired (e.g. the app
// was in the background). HA renews it shortly after the panel is visible again,
// so retry a few times before giving up. Our own backend never sends 401.
export const RETRY_DELAYS = [300, 800, 1500, 3000, 5000];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function request(path, opts = {}, fetchImpl = fetch, delays = RETRY_DELAYS) {
  let res = await fetchImpl(apiUrl(path), opts);
  for (const ms of delays) {
    if (res.status !== 401) break;
    await sleep(ms);
    res = await fetchImpl(apiUrl(path), opts);
  }
  return handle(res);
}

async function handle(res) {
  if (res.ok) return res.status === 204 ? null : res.json();
  if (res.status === 401) throw new Error(SESSION_EXPIRED);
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

export function getJson(path, fetchImpl = fetch, delays) {
  return request(path, { headers: { Accept: 'application/json' } }, fetchImpl, delays);
}

export function sendJson(method, path, body, fetchImpl = fetch, delays) {
  return request(
    path,
    {
      method,
      headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    },
    fetchImpl,
    delays,
  );
}

export function postForm(path, form, fetchImpl = fetch, delays) {
  return request(path, { method: 'POST', body: form }, fetchImpl, delays);
}

export function uploadFile(path, file, fetchImpl = fetch, delays) {
  const form = new FormData();
  form.append('file', file);
  return postForm(path, form, fetchImpl, delays);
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
