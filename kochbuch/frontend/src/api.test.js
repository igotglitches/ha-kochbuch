import { describe, expect, it } from 'vitest';
import { apiUrl, getJson } from './api.js';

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

describe('getJson', () => {
  it('throws on HTTP errors', async () => {
    const fake = async () => ({ ok: false, status: 502 });
    await expect(getJson('api/health', fake)).rejects.toThrow('HTTP 502');
  });
});
