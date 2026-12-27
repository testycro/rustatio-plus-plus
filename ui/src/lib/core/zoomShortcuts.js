import { resetZoom, zoomIn, zoomOut } from './zoomStore.svelte.js';

// Interface zoom: Ctrl/Cmd +, -, 0 and Ctrl/Cmd + wheel
export function createZoomShortcuts() {
  let zoomWheelAccumulator = 0;
  let zoomWheelLockedUntil = 0;

  function handleZoomKeydown(event) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;

    const { key, code } = event;

    if (key === '+' || key === '=' || code === 'NumpadAdd') {
      event.preventDefault();
      event.stopPropagation();
      zoomIn();
      return;
    }

    if (key === '-' || key === '_' || code === 'NumpadSubtract') {
      event.preventDefault();
      event.stopPropagation();
      zoomOut();
      return;
    }

    if (key === '0' || code === 'Numpad0') {
      event.preventDefault();
      event.stopPropagation();
      resetZoom();
    }
  }

  function handleZoomWheel(event) {
    if (!(event.ctrlKey || event.metaKey)) return;

    event.preventDefault();

    const now = Date.now();
    if (now < zoomWheelLockedUntil) return;

    zoomWheelAccumulator += event.deltaY;
    if (Math.abs(zoomWheelAccumulator) < 24) return;

    zoomWheelAccumulator = 0;
    zoomWheelLockedUntil = now + 120;

    if (event.deltaY < 0) {
      zoomIn();
    } else {
      zoomOut();
    }
  }

  return { handleZoomKeydown, handleZoomWheel };
}
