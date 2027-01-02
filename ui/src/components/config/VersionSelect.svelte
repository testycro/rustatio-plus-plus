<script>
  import { t } from '$lib/i18n/index.js';
  import { ChevronDown } from '@lucide/svelte';

  let {
    versions = [],
    value = $bindable(),
    defaultVersion = undefined,
    disabled = false,
    onchange,
    class: className = '',
  } = $props();

  let isOpen = $state(false);
  let containerRef = $state(null);

  // Ensure a version is always selected when versions are available
  $effect(() => {
    if (versions.length > 0 && (!value || !versions.includes(value))) {
      value = versions.includes(defaultVersion) ? defaultVersion : versions[0];
    }
  });

  function toggle() {
    if (!disabled) {
      isOpen = !isOpen;
    }
  }

  function select(version) {
    value = version;
    isOpen = false;
    onchange?.();
  }

  // Only the list closes, not the dialog around it
  function handleEscape(event) {
    if (event.key !== 'Escape' || !isOpen) return;
    event.preventDefault();
    event.stopPropagation();
    isOpen = false;
    containerRef?.querySelector('button')?.focus();
  }

  function handleKeydown(event) {
    if (event.key === 'Escape') {
      handleEscape(event);
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      toggle();
    }
  }

  function handleOptionKeydown(event, version) {
    if (event.key === 'Escape') {
      handleEscape(event);
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      select(version);
    }
  }

  // Close dropdown when clicking outside
  function handleClickOutside(event) {
    if (containerRef && !containerRef.contains(event.target)) {
      isOpen = false;
    }
  }

  $effect(() => {
    if (isOpen) {
      // Before the dialogs, which keep the clicks for themselves
      document.addEventListener('pointerdown', handleClickOutside, true);
      return () => document.removeEventListener('pointerdown', handleClickOutside, true);
    }
  });
</script>

<div class="relative {className}" bind:this={containerRef}>
  <!-- Selected value button -->
  <button
    type="button"
    {disabled}
    onclick={toggle}
    onkeydown={handleKeydown}
    class="flex h-9 w-full items-center justify-between rounded-md border border-input bg-background px-3 py-2 text-sm ring-offset-background focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-2 disabled:cursor-not-allowed disabled:opacity-50"
  >
    <span class="truncate">
      {#if value}
        {value}
      {:else}
        <span class="text-muted-foreground">{t('Select version...')}</span>
      {/if}
    </span>
    <ChevronDown
      size={16}
      class="ml-2 flex-shrink-0 text-muted-foreground transition-transform {isOpen
        ? 'rotate-180'
        : ''}"
    />
  </button>

  <!-- Dropdown menu -->
  {#if isOpen}
    <div class="absolute z-50 mt-1 max-h-48 w-full overflow-y-auto border border-border bg-popover">
      {#each versions as version (version)}
        <button
          type="button"
          onclick={() => select(version)}
          onkeydown={e => handleOptionKeydown(e, version)}
          class="flex w-full items-center px-3 py-2 text-sm hover:bg-muted transition-colors first:rounded-t-md last:rounded-b-md {version ===
          value
            ? 'bg-muted'
            : ''}"
        >
          {version}
        </button>
      {/each}
    </div>
  {/if}
</div>
