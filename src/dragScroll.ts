/**
 * Click-and-drag to scroll any horizontally scrollable row (category chips, skin rows …).
 * Vertical areas keep normal behaviour so text selection still works; dragging their
 * scrollbar is left to the browser, but the player's character still hangs on to the cursor.
 */
import { grabBuddy, moveBuddy, releaseBuddy } from './dragBuddy';

const DRAG_THRESHOLD = 5;

function scroller(start: Element | null, axis: 'x' | 'y'): HTMLElement | null {
  for (let el = start; el && el !== document.body; el = el.parentElement) {
    if (!(el instanceof HTMLElement)) continue;
    const overflows = axis === 'x' ? el.scrollWidth > el.clientWidth + 1 : el.scrollHeight > el.clientHeight + 1;
    if (!overflows) continue;
    const o = getComputedStyle(el)[axis === 'x' ? 'overflowX' : 'overflowY'];
    if (o === 'auto' || o === 'scroll') return el;
  }
  return null;
}

/** Matches `::-webkit-scrollbar-thumb { min-height / min-width }` in index.css. */
const MIN_THUMB = 40;
/** Let go anyway if nothing at all happens for this long (mouseup can get lost). */
const IDLE_RELEASE_MS = 6000;

/** How far along its track the scrollbar thumb is, in px. Scrollbar buttons are hidden. */
function thumbOffset(el: HTMLElement, axis: 'x' | 'y'): number {
  const track = axis === 'y' ? el.clientHeight : el.clientWidth;
  const size = axis === 'y' ? el.scrollHeight : el.scrollWidth;
  const pos = axis === 'y' ? el.scrollTop : el.scrollLeft;
  const range = size - track;
  if (range <= 0) return 0;
  const thumb = Math.max(MIN_THUMB, (track * track) / size);
  return (pos / range) * (track - thumb);
}

/**
 * Holding a scrollbar thumb. The browser stops sending mousemove while it drags the thumb,
 * so the character rides the thumb itself: its position comes from the scroll offset.
 */
function followScrollbar(e: MouseEvent, el: HTMLElement, axis: 'x' | 'y') {
  const startX = e.clientX;
  const startY = e.clientY;
  const startThumb = thumbOffset(el, axis);
  let lastThumb = startThumb;
  let lastActivity = performance.now();
  let raf: number | null = null;
  grabBuddy(startX, startY);

  const follow = () => {
    const off = thumbOffset(el, axis);
    const now = performance.now();
    if (off !== lastThumb) {
      lastThumb = off;
      lastActivity = now;
    }
    const d = off - startThumb;
    if (axis === 'y') moveBuddy(startX, startY + d);
    else moveBuddy(startX + d, startY);
    if (now - lastActivity > IDLE_RELEASE_MS) return done();
    raf = requestAnimationFrame(follow);
  };
  const activity = () => {
    lastActivity = performance.now();
  };
  const move = (ev: MouseEvent) => {
    // First move with no button held means the drag ended without a mouseup reaching us.
    if (ev.buttons === 0) done();
    else activity();
  };
  const done = () => {
    if (raf != null) cancelAnimationFrame(raf);
    raf = null;
    window.removeEventListener('mouseup', done, true);
    window.removeEventListener('pointerup', done, true);
    window.removeEventListener('mousemove', move, true);
    window.removeEventListener('blur', done);
    el.removeEventListener('scroll', activity);
    releaseBuddy();
  };
  window.addEventListener('mouseup', done, true);
  window.addEventListener('pointerup', done, true);
  window.addEventListener('mousemove', move, true);
  window.addEventListener('blur', done);
  el.addEventListener('scroll', activity, { passive: true });
  raf = requestAnimationFrame(follow);
}

export function installDragScroll() {
  let el: HTMLElement | null = null;
  let startX = 0;
  let startLeft = 0;
  let dragging = false;

  const onMove = (e: MouseEvent) => {
    if (!el) return;
    const dx = e.clientX - startX;
    if (!dragging && Math.abs(dx) < DRAG_THRESHOLD) return;
    if (!dragging) {
      dragging = true;
      el.classList.add('is-drag-scrolling');
      grabBuddy(e.clientX, e.clientY);
    }
    el.scrollLeft = startLeft - dx;
    moveBuddy(e.clientX, e.clientY);
    e.preventDefault();
  };

  const onUp = () => {
    window.removeEventListener('mousemove', onMove);
    window.removeEventListener('mouseup', onUp);
    if (el && dragging) {
      el.classList.remove('is-drag-scrolling');
      releaseBuddy();
      // Swallow the click that ends a drag so chips/cards don't activate. The click fires
      // right after mouseup, so drop the guard next tick in case it never comes.
      const swallow = (ev: MouseEvent) => {
        ev.stopPropagation();
        ev.preventDefault();
      };
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, { capture: true }), 0);
    }
    dragging = false;
    el = null;
  };

  window.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    const target = e.target as Element | null;
    // Mousedown on a scrollbar targets the scrolling element itself, outside its client box.
    const vertical = scroller(target, 'y');
    if (vertical) {
      const r = vertical.getBoundingClientRect();
      if (e.clientX > r.left + vertical.clientLeft + vertical.clientWidth) return followScrollbar(e, vertical, 'y');
    }
    if (target?.closest('input, textarea, select, [contenteditable="true"], [data-no-drag-scroll]')) return;
    const row = scroller(target, 'x');
    if (!row) return;
    const rect = row.getBoundingClientRect();
    if (e.clientY > rect.top + row.clientTop + row.clientHeight) return followScrollbar(e, row, 'x');
    el = row;
    startX = e.clientX;
    startLeft = row.scrollLeft;
    dragging = false;
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  });
}
