// Relative URLs only: under ingress the page lives at
// /api/hassio_ingress/<token>/, so "api/health" resolves inside that prefix.
export function apiUrl(path) {
  return path.replace(/^\/+/, '');
}

export async function getJson(path, fetchImpl = fetch) {
  const res = await fetchImpl(apiUrl(path), { headers: { Accept: 'application/json' } });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}
