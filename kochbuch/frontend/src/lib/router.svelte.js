import { parseHash } from './routes.js';

export const router = $state({ route: parseHash(window.location.hash) });

window.addEventListener('hashchange', () => {
  const next = parseHash(window.location.hash);
  const samePage = next.name === router.route.name && next.slug === router.route.slug;
  router.route = next;
  if (!samePage) window.scrollTo(0, 0);
});

/** Change the URL. With replace=true the history entry is replaced (for scaling controls). */
export function navigate(hash, { replace = false } = {}) {
  if (replace) {
    history.replaceState(null, '', hash);
    router.route = parseHash(hash);
  } else {
    window.location.hash = hash;
  }
}
