import { describe, expect, it } from 'vitest';
import { parseHash, recipeHash } from './routes.js';

describe('parseHash', () => {
  it.each([
    ['', { name: 'browse', params: {} }],
    ['#/', { name: 'browse', params: {} }],
    ['#/new', { name: 'edit', slug: null, params: {} }],
    ['#/info', { name: 'info', params: {} }],
    ['#/import', { name: 'import', params: {} }],
    ['#/r/kuchen', { name: 'recipe', slug: 'kuchen', params: {} }],
    ['#/capture', { name: 'capture', params: {} }],
    ['#/shopping', { name: 'shopping', params: {} }],
    ['#/new?draft=abc', { name: 'edit', slug: null, params: { draft: 'abc' } }],
    ['#/r/kuchen/edit', { name: 'edit', slug: 'kuchen', params: {} }],
    ['#/r/kuchen/cook?servings=6&units=metric', { name: 'cook', slug: 'kuchen', params: { servings: '6', units: 'metric' } }],
    ['#/r/kuchen/foo', { name: 'notfound', params: {} }],
    ['#/irgendwas', { name: 'notfound', params: {} }],
  ])('%s', (hash, expected) => {
    expect(parseHash(hash)).toEqual(expected);
  });
});

describe('recipeHash', () => {
  it('round-trips through parseHash', () => {
    const h = recipeHash('kuchen', 'cook', { servings: 8, form: 'rund 20', units: '' });
    expect(h).toBe('#/r/kuchen/cook?servings=8&form=rund+20');
    expect(parseHash(h)).toEqual({ name: 'cook', slug: 'kuchen', params: { servings: '8', form: 'rund 20' } });
  });
});
