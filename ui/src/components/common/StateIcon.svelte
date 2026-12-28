<script>
  import { cn } from '$lib/core/utils.js';
  import { Pause, Square, Moon, LoaderCircle, AlertTriangle } from '@lucide/svelte';
  import { getStateMeta, getTone } from '$lib/core/statusMeta.js';

  // State of an instance as a small shape in its color: the shape tells it apart without the
  // color. Decorative: the text around it names the state.
  let { state = null, size = 10, class: className = '' } = $props();

  const ICONS = { pause: Pause, square: Square, moon: Moon, alert: AlertTriangle };

  let meta = $derived(getStateMeta(state));
  let tone = $derived(getTone(meta.tone));
  let Icon = $derived(ICONS[meta.icon] ?? null);
</script>

<span
  class={cn('inline-flex flex-shrink-0 items-center justify-center', tone.text, className)}
  aria-hidden="true"
>
  {#if meta.spin}
    <LoaderCircle {size} class="animate-spin" />
  {:else if Icon}
    <Icon {size} fill={meta.icon === 'alert' ? 'none' : 'currentColor'} strokeWidth={2.5} />
  {:else}
    <span class={cn('h-1.5 w-1.5 rounded-full', tone.dot)}></span>
  {/if}
</span>
