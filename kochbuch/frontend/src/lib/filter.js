export const STATUS_LABELS = {
  gesammelt: 'Gesammelt',
  ausprobiert: 'Ausprobiert',
  bewährt: 'Bewährt',
  standard: 'Standard',
};

export function fold(s) {
  return String(s ?? '')
    .toLowerCase()
    .replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss')
    .normalize('NFKD').replace(/[̀-ͯ]/g, '');
}

/** Filter recipe summaries by free text (title, tags, ingredients), status and tag. */
export function filterRecipes(recipes, { q = '', status = '', tag = '' } = {}) {
  const words = fold(q).split(/\s+/).filter(Boolean);
  return recipes
    .filter((r) => !status || r.status === status)
    .filter((r) => !tag || r.tags.includes(tag))
    .filter((r) => {
      if (!words.length) return true;
      const hay = fold([r.title, ...r.tags, ...(r.ingredients || [])].join(' '));
      return words.every((w) => hay.includes(w));
    })
    .sort((a, b) => a.title.localeCompare(b.title, 'de'));
}

export function allTags(recipes) {
  const counts = new Map();
  for (const r of recipes) for (const t of r.tags) counts.set(t, (counts.get(t) || 0) + 1);
  return [...counts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], 'de')).map(([t]) => t);
}

export function formatMinutes(m) {
  if (m === null || m === undefined) return '';
  if (m < 60) return `${m} Min.`;
  const h = Math.floor(m / 60);
  const r = m % 60;
  return r ? `${h} Std. ${r} Min.` : `${h} Std.`;
}

/** Format a servings number the German way ("4", "4,5"). */
export function formatServings(n) {
  if (n === null || n === undefined) return '';
  return String(Math.round(n * 10) / 10).replace('.', ',');
}
