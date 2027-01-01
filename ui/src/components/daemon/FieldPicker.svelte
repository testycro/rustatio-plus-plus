<script>
  // Choice of a field by its name in plain words: the usual ones first, and a search.
  import { ChevronDown, Search } from '@lucide/svelte';
  import { fieldGroups, labelOf, words } from '$lib/daemon/plain.js';
  import { field as input } from '$lib/daemon/ui.js';

  let { value, fields, common, onpick, label } = $props();
  let open = $state(false);
  let search = $state('');
  let button = $state(null);
  let groups = $derived(open ? fieldGroups(fields, common, search) : []);

  function pick(name) {
    open = false;
    search = '';
    button?.focus();
    if (name !== value) onpick(name);
  }
</script>

<div
  role="presentation"
  onkeydown={event => {
    if (event.key !== 'Escape' || !open) return;
    event.preventDefault();
    open = false;
    button?.focus();
  }}
>
  <button
    bind:this={button}
    type="button"
    class="{input} flex w-full cursor-pointer items-center gap-1.5 text-left font-semibold"
    aria-expanded={open}
    aria-label="{label}{words.sep}{labelOf(value)}"
    title={value}
    onclick={() => (open = !open)}
  >
    <span class="min-w-0 flex-1 truncate">{labelOf(value)}</span>
    <ChevronDown size={12} class="shrink-0 opacity-60" aria-hidden="true" />
  </button>
  {#if open}
    <div class="wf-picker">
      <div class="wf-picker-search">
        <Search size={12} aria-hidden="true" />
        <input
          type="text"
          {@attach element => element.focus()}
          bind:value={search}
          placeholder={words.search}
          aria-label={words.search}
          onkeydown={event => {
            const first = groups[0]?.fields[0];
            if (event.key !== 'Enter') return;
            event.preventDefault(); // it would press the button that takes the focus back
            if (first) pick(first);
          }}
        />
      </div>
      <div class="wf-picker-list">
        {#each groups as group (group.key)}
          <div class="wf-picker-title">{group.title}</div>
          {#each group.fields as name (name)}
            <button
              type="button"
              class:wf-picked={name === value}
              title={name}
              onclick={() => pick(name)}
            >
              {labelOf(name)}
            </button>
          {/each}
        {:else}
          <p class="px-2 py-1 text-xs text-muted-foreground">{words.nothing}</p>
        {/each}
      </div>
    </div>
  {/if}
</div>
