import { describe, expect, it } from 'vitest';
import { SESSION_EXPIRED, apiUrl, getJson, photoUrl, query, sendJson } from './api.js';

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

describe('expired Home Assistant session (401)', () => {
  const ok = { ok: true, status: 200, json: async () => ({ fine: true }) };
  const denied = { ok: false, status: 401, json: async () => { throw new Error('html'); } };

  it('retries until HA has renewed the session', async () => {
    const answers = [denied, denied, ok];
    let calls = 0;
    const fake = async () => answers[calls++];
    await expect(getJson('api/recipes', fake, [0, 0, 0])).resolves.toEqual({ fine: true });
    expect(calls).toBe(3);
  });

  it('gives a German explanation instead of "HTTP 401"', async () => {
    let calls = 0;
    const fake = async () => { calls++; return denied; };
    await expect(sendJson('PUT', 'api/recipes/x', {}, fake, [0, 0])).rejects.toThrow(SESSION_EXPIRED);
    expect(calls).toBe(3);
  });

  it('does not retry other errors', async () => {
    let calls = 0;
    const fake = async () => { calls++; return { ok: false, status: 404, json: async () => ({ detail: 'weg' }) }; };
    await expect(getJson('api/x', fake, [0, 0])).rejects.toThrow('weg');
    expect(calls).toBe(1);
  });
});
