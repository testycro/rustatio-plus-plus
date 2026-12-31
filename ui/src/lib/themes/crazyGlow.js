/**
 * The glow around whatever can be clicked, typed in or dragged, under the pointer. The same for all
 * the Crazy themes, in the hue of each of them. A single element laid over the hovered one: nothing
 * cuts it, and it does not compete with the shadows and animations of the themes.
 * Loaded by themeStore only while a Crazy theme is selected.
 */
import { placeRow } from './crazyRows.js';

const ROWS = 'tbody tr.group, [data-list-row]';
const TARGETS = `button, a[href], input, select, textarea, summary, label:has(input), ${ROWS}, [role="button"], [role="switch"], [role="tab"], [role="slider"], [role="option"], [role="menuitem"], [role="checkbox"]`;
const TILTED = ['crazy-lean', 'cg-tilt']; // Crazy Plus also tilts the row itself: its box will do

/** Main hue of each theme. */
const HUES = {
  'crazy-plus': () => 48,
  'crazy-galaxy': () =>
    // The colors of the galaxy may drift
    parseFloat(document.documentElement.style.getPropertyValue('--cg-hue')),
  'crazy-earth': settings => settings.gem,
  'crazy-nature': settings => settings.hue2,
};

function interactive(element) {
  const known = element.closest?.(TARGETS);
  if (known) return known.matches(':disabled, [aria-disabled="true"]') ? null : known;
  // Anything else that shows a hand: take the whole of it
  let found = null;
  for (let e = element; e instanceof Element && getComputedStyle(e).cursor === 'pointer';)
    [found, e] = [e, e.parentElement];
  return found;
}

/**
 * @param {string} theme
 * @param {object} settings see crazySettings/glow.js, read at every frame
 * @returns {() => void} removes everything that was added
 */
export function startCrazyGlow(theme, settings) {
  const controller = new AbortController();
  const { signal } = controller;
  const glow = document.createElement('div');
  glow.id = 'crazy-glow';
  glow.setAttribute('aria-hidden', 'true');
  document.body.append(glow);
  let target = null,
    frameId = 0;

  const place = () => {
    // A row lies in a panel that may be tilted: its bounding box would be too large
    const row = target.matches(ROWS) && TILTED.find(name => target.closest(`.${name}`));
    if (row) {
      const strip = placeRow(target, row);
      if (!strip) return false;
      glow.style.width = `${strip.w}px`;
      glow.style.height = `${strip.h}px`;
      glow.style.transform = `matrix(${strip.matrix}) translate(${strip.x}px, ${strip.y}px)`;
      return true;
    }
    const box = target.getBoundingClientRect();
    if (!box.width || !box.height) return false;
    glow.style.width = `${box.width}px`;
    glow.style.height = `${box.height}px`;
    glow.style.transform = `translate(${box.left}px, ${box.top}px)`;
    return true;
  };

  const frame = () => {
    frameId = 0;
    const shown = target?.isConnected && settings.halo > 0 && place();
    glow.classList.toggle('on', !!shown);
    if (!target?.isConnected) return;
    const hue = HUES[theme]?.(settings) ?? settings.hue;
    glow.style.setProperty('--hue', hue);
    glow.style.setProperty('--size', `${settings.haloSize}px`);
    glow.style.setProperty('--power', settings.halo);
    glow.style.borderRadius = getComputedStyle(target).borderRadius;
    frameId = requestAnimationFrame(frame);
  };
  const aim = element => {
    if (element === target) return;
    target = element;
    frameId ||= requestAnimationFrame(frame);
  };

  addEventListener(
    'pointerover',
    event => event.pointerType !== 'touch' && aim(interactive(event.target)),
    { signal }
  );
  document.documentElement.addEventListener('pointerleave', () => aim(null), { signal });

  return () => {
    controller.abort();
    cancelAnimationFrame(frameId);
    glow.remove();
  };
}
