<script>
  let { name, filled = false } = $props();
  // one stroke style for all symbols; glyphs and emoji differ too much between platforms
  const PATHS = {
    up: 'M12 20V4M5 11l7-7 7 7',
    down: 'M12 4v16M5 13l7 7 7-7',
    trash: 'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7',
    // drawn 1 unit high: the heavy body would otherwise make it look low next to text
    camera: 'M3 6h4l2-3h6l2 3h4v13H3zM15.5 12a3.5 3.5 0 1 1-7 0a3.5 3.5 0 1 1 7 0',
    left: 'M15 4l-8 8 8 8',
    right: 'M9 4l8 8-8 8',
    chevron: 'M6 9l6 6 6-6',
    check: 'M4 12.5l5 5L20 6.5',
    x: 'M6 6l12 12M18 6L6 18',
    plus: 'M12 4v16M4 12h16',
    minus: 'M4 12h16',
    pin: 'M7 3h10M9 3v6l-3 4h12l-3-4V3M12 13v8',
    cart: 'M2 3h3l3 12h11l2-9H6M9 20h.01M18 20h.01',
    clock: 'M4 13a8 8 0 1 0 16 0a8 8 0 1 0-16 0M12 9v4l3 2M9 2h6',
    hand: 'M7 13V6a1.5 1.5 0 0 1 3 0v5V4a1.5 1.5 0 0 1 3 0v7V5a1.5 1.5 0 0 1 3 0v7V8a1.5 1.5 0 0 1 3 0v7a7 7 0 0 1-7 7c-3 0-4-1-6-4l-2-4c-.5-1.5 1.5-2.500 2.500-1z',
    flame: 'M12 22a7 7 0 0 1-7-7c0-3 2-5 3-6 0 2 1 3 2 3 0-4 1-7 3-10 1 4 6 7 6 13a7 7 0 0 1-7 7z',
    pot: 'M5 11v5a4 4 0 0 0 4 4h6a4 4 0 0 0 4-4v-5M3 11h18M6 11a6 4.5 0 0 1 12 0M12 6.500V4M5 14H2M19 14h3',
    book: 'M12 6c-2-2-5-2-9-1v14c4-1 7-1 9 1 2-2 5-2 9-1V5c-4-1-7-1-9 1zM12 6v14',
    done: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M8 12l3 3 5-6',
    info: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M12 11v6M12 7h.01',
    warning: 'M12 3L2 20h20zM12 10v4M12 17h.01',
    bulb: 'M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.5V16h8v-1.5A7 7 0 0 0 12 2z',
  };
</script>

<svg viewBox="0 0 24 24" class:filled aria-hidden="true"><path d={PATHS[name]} /></svg>

<style>
  svg { width: 1.25em; height: 1.25em; flex: none; vertical-align: -0.25em; fill: none; stroke: currentColor; stroke-width: var(--icon-stroke, 2.4); stroke-linecap: round; stroke-linejoin: round; }
  .filled { fill: currentColor; }
</style>
