<script>
  import { cn } from '$lib/core/utils.js';
  import Dropdown from './Dropdown.svelte';

  let { class: className = '', value = $bindable(), children, ...props } = $props();
</script>

<Dropdown
  bind:value
  class={cn(
    'flex h-8 w-full items-center justify-between rounded-md border border-input bg-background px-2.5 py-1 text-xs text-foreground focus:border-ring focus:outline-none focus:ring-1 focus:ring-ring/50',
    className
  )}
  {...props}
>
  {@render children?.()}
</Dropdown>
