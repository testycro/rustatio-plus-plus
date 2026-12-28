<script>
  import { AlertTriangle, CircleX } from '@lucide/svelte';
  import { t } from '$lib/i18n/index.js';
  import { cn } from '$lib/core/utils.js';

  // Warning or error of a grid row. A button, so the keyboard reaches it and screen readers read
  // it; its message shows on hover, focus or click, above everything else (top layer).
  let { issue } = $props();

  let isError = $derived(issue.statusType === 'error');
  let label = $derived(
    isError
      ? t('Error: {message}', { message: issue.statusMessage })
      : t('Warning: {message}', { message: issue.statusMessage })
  );
  let tip = $state(null);
  let open = $state(false);
  // Old web views without popovers: the native tooltip
  const hasPopover = typeof HTMLElement !== 'undefined' && 'showPopover' in HTMLElement.prototype;

  $effect(() => {
    if (!open) return;
    const controller = new AbortController();
    const { signal } = controller;
    window.addEventListener('scroll', hide, { capture: true, signal });
    window.addEventListener('resize', hide, { signal });
    window.addEventListener('keydown', event => event.key === 'Escape' && hide(), { signal });
    return () => controller.abort();
  });

  function show(event) {
    if (!hasPopover || !tip) return;
    const rect = event.currentTarget.getBoundingClientRect();
    if (!open) tip.showPopover();
    open = true;
    const below = rect.bottom + tip.offsetHeight + 4 < innerHeight;
    tip.style.left = `${Math.max(4, Math.min(rect.left, innerWidth - tip.offsetWidth - 4))}px`;
    tip.style.top = `${below ? rect.bottom + 4 : Math.max(4, rect.top - tip.offsetHeight - 4)}px`;
  }

  function hide() {
    if (!open) return;
    open = false;
    tip?.hidePopover();
  }
</script>

<button
  type="button"
  class={cn(
    'inline-flex shrink-0 cursor-help items-center focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring',
    isError ? 'text-stat-danger' : 'text-stat-ratio'
  )}
  aria-label={label}
  title={hasPopover ? undefined : label}
  onmouseenter={show}
  onmouseleave={hide}
  onfocus={show}
  onblur={hide}
  onclick={event => {
    event.stopPropagation();
    show(event);
  }}
  ondblclick={event => event.stopPropagation()}
>
  {#if isError}
    <CircleX size={11} aria-hidden="true" />
  {:else}
    <AlertTriangle size={11} aria-hidden="true" />
  {/if}
</button>
{#if hasPopover}
  <span
    bind:this={tip}
    popover="manual"
    aria-hidden="true"
    class="pointer-events-none fixed inset-auto m-0 max-w-[min(24rem,95vw)] border border-border bg-popover px-2 py-1 text-xs whitespace-normal text-popover-foreground [overflow-wrap:anywhere]"
  >
    {issue.statusMessage}
  </span>
{/if}
