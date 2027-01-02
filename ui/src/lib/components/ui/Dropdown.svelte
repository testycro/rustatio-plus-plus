<script>
  import { tick } from 'svelte';
  import { Check, ChevronDown } from '@lucide/svelte';
  import { cn } from '$lib/core/utils.js';
  import { firstEnabled, lastEnabled, nextEnabled, typeaheadMatch } from './dropdownNav.js';

  // A dropdown drawn by the app, so it follows the theme, used like a <select>: same <option>
  // children, `bind:value` or `value` + `onchange`. A hidden native <select> keeps the value and
  // fires the events; the button in front of it is the "select-only combobox" of the ARIA
  // practices (the focus stays on it, the list follows with aria-activedescendant).
  let {
    value = $bindable(),
    disabled = false,
    class: className = '',
    id = undefined,
    'aria-label': ariaLabel = undefined,
    'aria-labelledby': ariaLabelledby = undefined,
    title = undefined,
    children,
    ...props
  } = $props();

  const uid = `dropdown-${Math.random().toString(36).slice(2, 10)}`;
  const hasPopover = typeof HTMLElement !== 'undefined' && 'showPopover' in HTMLElement.prototype;

  let select = $state(null);
  let button = $state(null);
  let list = $state(null);
  let options = $state([]);
  let selectedIndex = $state(-1);
  let open = $state(false);
  let active = $state(-1);
  let typed = '';
  let typedAt = 0;

  let selectedLabel = $derived(options[selectedIndex]?.label ?? '');

  function read() {
    if (!select) return;
    options = [...select.options].map(option => ({
      label: option.textContent.trim(),
      disabled: option.disabled || Boolean(option.parentElement?.disabled),
      group: option.parentElement?.tagName === 'OPTGROUP' ? option.parentElement.label : null,
    }));
    selectedIndex = select.selectedIndex;
  }

  // The options can change (translations, lists loaded later) and so can the value
  $effect(() => {
    if (!select) return;
    read();
    const observer = new MutationObserver(() => queueMicrotask(read));
    observer.observe(select, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
    });
    return () => observer.disconnect();
  });

  $effect(() => {
    void value;
    queueMicrotask(read);
  });

  function choose(index) {
    if (index < 0 || options[index]?.disabled) return;
    if (index !== select.selectedIndex) {
      select.selectedIndex = index;
      select.dispatchEvent(new Event('change', { bubbles: true }));
    }
    read();
    close();
  }

  async function show() {
    if (disabled || open) return;
    read();
    active = options[selectedIndex]?.disabled === false ? selectedIndex : firstEnabled(options);
    open = true;
    await tick();
    if (!list) return;
    if (hasPopover) list.showPopover();
    place();
    scrollToActive();
  }

  function close() {
    if (!open) return;
    if (hasPopover && list?.matches(':popover-open')) list.hidePopover();
    open = false;
    active = -1;
  }

  function place() {
    if (!button || !list) return;
    const rect = button.getBoundingClientRect();
    list.style.minWidth = `${rect.width}px`;
    const height = list.offsetHeight;
    const below = rect.bottom + height + 4 <= innerHeight || rect.top < height + 4;
    list.style.top = `${below ? rect.bottom + 2 : rect.top - height - 2}px`;
    list.style.left = `${Math.max(4, Math.min(rect.left, innerWidth - list.offsetWidth - 4))}px`;
  }

  function scrollToActive() {
    if (active < 0 || !list) return;
    list.querySelector(`#${uid}-${active}`)?.scrollIntoView({ block: 'nearest' });
  }

  async function move(index) {
    if (index < 0) return;
    active = index;
    await tick();
    scrollToActive();
  }

  function onTyped(key) {
    const now = Date.now();
    typed = now - typedAt > 700 ? key : typed + key;
    typedAt = now;
    const match = typeaheadMatch(options, open ? active : selectedIndex, typed);
    if (match < 0) return;
    if (open) move(match);
    else choose(match);
  }

  function onKeydown(event) {
    const { key } = event;
    if (!open) {
      if (key === 'Enter' || key === ' ' || key === 'ArrowDown' || key === 'ArrowUp') {
        event.preventDefault();
        show();
      } else if (key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
        onTyped(key);
      }
      return;
    }
    if (key === 'Escape') {
      // Only the list closes, not the dialog around it
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (key === 'Tab') {
      close();
    } else if (key === 'Enter' || (key === ' ' && Date.now() - typedAt > 700)) {
      event.preventDefault();
      choose(active);
    } else if (key === 'ArrowUp' && event.altKey) {
      event.preventDefault();
      choose(active);
    } else if (key === 'ArrowDown' || key === 'ArrowUp') {
      event.preventDefault();
      move(nextEnabled(options, active, key === 'ArrowDown' ? 1 : -1));
    } else if (key === 'PageDown' || key === 'PageUp') {
      event.preventDefault();
      move(nextEnabled(options, active, key === 'PageDown' ? 10 : -10));
    } else if (key === 'Home' || key === 'End') {
      event.preventDefault();
      move(key === 'Home' ? firstEnabled(options) : lastEnabled(options));
    } else if (key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      onTyped(key);
    }
  }

  // Closed by a click elsewhere, or when the page moves under it: what scrolls holds the button.
  // Anything else may scroll by itself meanwhile, such as the logs at each new line
  $effect(() => {
    if (!open) return;
    const controller = new AbortController();
    const { signal } = controller;
    const outside = event => {
      if (!button?.contains(event.target) && !list?.contains(event.target)) close();
    };
    document.addEventListener('pointerdown', outside, { capture: true, signal });
    window.addEventListener('scroll', event => event.target.contains?.(button) && close(), {
      capture: true,
      signal,
    });
    window.addEventListener('resize', close, { signal });
    return () => controller.abort();
  });
</script>

<button
  bind:this={button}
  type="button"
  {id}
  {title}
  {disabled}
  role="combobox"
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={open ? `${uid}-list` : undefined}
  aria-activedescendant={open && active >= 0 ? `${uid}-${active}` : undefined}
  aria-label={ariaLabel}
  aria-labelledby={ariaLabelledby}
  class={cn(
    'inline-flex min-w-0 cursor-pointer items-center justify-between gap-1.5 text-left disabled:cursor-not-allowed disabled:opacity-50',
    className
  )}
  onclick={() => (open ? close() : show())}
  onkeydown={onKeydown}
>
  <!-- As wide as the longest option, like a native select: the width does not jump -->
  <span class="grid min-w-0 overflow-hidden">
    {#each options as option, index (index)}
      <span class="invisible truncate [grid-area:1/1]" aria-hidden="true">{option.label}</span>
    {/each}
    <span class="truncate [grid-area:1/1]">{selectedLabel}</span>
  </span>
  <ChevronDown
    size={12}
    class={cn('shrink-0 opacity-60 transition-transform', open && 'rotate-180')}
    aria-hidden="true"
  />
</button>
<select
  bind:this={select}
  bind:value
  {disabled}
  hidden
  aria-hidden="true"
  tabindex="-1"
  onchange={read}
  {...props}
>
  {@render children?.()}
</select>
{#if open}
  <!-- Inside a <label>, a click in the list would also click the button, and open it again -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
  <div
    bind:this={list}
    id="{uid}-list"
    role="listbox"
    aria-label={ariaLabel}
    aria-labelledby={ariaLabel ? undefined : ariaLabelledby || id}
    popover={hasPopover ? 'manual' : undefined}
    onclick={event => event.preventDefault()}
    class="fixed inset-auto z-[200] m-0 max-h-64 overflow-y-auto border border-border bg-popover py-1 text-xs text-popover-foreground shadow-lg"
  >
    {#each options as option, index (index)}
      {#if option.group && option.group !== options[index - 1]?.group}
        <div
          role="presentation"
          class="px-2.5 pb-0.5 pt-1.5 text-[0.625rem] font-semibold uppercase tracking-wider text-muted-foreground"
        >
          {option.group}
        </div>
      {/if}
      <!-- The keyboard drives the list from the button (aria-activedescendant) -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
      <div
        id="{uid}-{index}"
        role="option"
        aria-selected={index === selectedIndex}
        aria-disabled={option.disabled || undefined}
        class={cn(
          'flex cursor-pointer items-center gap-2 whitespace-nowrap px-2.5 py-1',
          index === active && 'bg-muted',
          index === selectedIndex && 'font-semibold text-primary',
          option.disabled && 'cursor-not-allowed opacity-50'
        )}
        onpointerdown={event => event.preventDefault()}
        onpointermove={() => !option.disabled && (active = index)}
        onclick={() => {
          choose(index);
          button?.focus();
        }}
      >
        <span class="flex-1">{option.label}</span>
        {#if index === selectedIndex}
          <Check size={11} class="shrink-0" aria-hidden="true" />
        {/if}
      </div>
    {/each}
  </div>
{/if}
