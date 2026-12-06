import { describe, expect, it } from 'vitest';
import { apiUrl, getJson, photoUrl, query, sendJson } from './api.js';

describe('apiUrl', () => {
  it('never produces absolute paths (ingress safe)', () => {
    expect(apiUrl('/api/health')).toBe('api/health');
    expect(apiUrl('api/health')).toBe('api/health');
  });

  it('resolves inside the ingress prefix', () => {
    const base = 'https://ha.example/api/hassio_ingress/abc123/';
    expect(new URL(apiUrl('/api/health'), base).pathname).toBe('/api/hassio_ingress/abc123/api/health');
  });
});

describe('requests', () => {
  it('throws the German detail message from the backend', async () => {
    const fake = async () => ({ ok: false, status: 422, json: async () => ({ detail: 'Das Rezept braucht einen Titel.' }) });
    await expect(sendJson('POST', 'api/recipes', {}, fake)).rejects.toThrow('Das Rezept braucht einen Titel.');
  });

  it('falls back to the status code', async () => {
    const fake = async () => ({ ok: false, status: 502, json: async () => { throw new Error('html'); } });
    await expect(getJson('api/health', fake)).rejects.toThrow('HTTP 502');
  });

  it('sends JSON bodies to relative URLs', async () => {
    let seen;
    const fake = async (url, opts) => { seen = { url, opts }; return { ok: true, status: 200, json: async () => ({ ok: 1 }) }; };
    await sendJson('PUT', '/api/recipes/x', { a: 1 }, fake);
    expect(seen.url).toBe('api/recipes/x');
    expect(seen.opts.method).toBe('PUT');
    expect(JSON.parse(seen.opts.body)).toEqual({ a: 1 });
  });
});

describe('helpers', () => {
  it('builds photo URLs only when a photo exists', () => {
    expect(photoUrl('kuchen', null)).toBeNull();
    expect(photoUrl('kuchen', 5, 'thumb')).toBe('api/recipes/kuchen/photo?size=thumb&v=5');
  });

  it('builds query strings without empty values', () => {
    expect(query({ servings: 6, form: '', units: 'metric', x: null })).toBe('?servings=6&units=metric');
    expect(query({})).toBe('');
  });
});
