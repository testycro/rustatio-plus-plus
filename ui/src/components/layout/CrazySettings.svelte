<script>
  import { t } from '$lib/i18n/index.js';
  import { ChevronDown, SlidersHorizontal, X } from '@lucide/svelte';
  import { cn } from '$lib/core/utils.js';
  import {
    CRAZY_SCHEMAS,
    changedSettings,
    completeSettings,
    formatSetting,
  } from '$lib/themes/crazySettings/index.js';
  import {
    changeCrazySettings,
    presetCrazySettings,
    runCrazyAction,
    shuffleCrazySettings,
    watchCrazySettings,
  } from '$lib/themes/crazyStore.svelte.js';
  import { getEffectiveTheme, getThemeName } from '$lib/themes/themeStore.svelte.js';

  let open = $state(false);
  let openGroup = $state(0);
  let themeId = $derived(getEffectiveTheme());
  let schema = $derived(CRAZY_SCHEMAS[themeId]);
  let values = $derived(schema ? watchCrazySettings(themeId) : {});
  let current = $derived(schema ? JSON.stringify(changedSettings(schema, values)) : '');
  let presets = $derived(
    schema
      ? [[t('Default'), {}], ...schema.presets].map(([name, preset]) => ({
          name,
          preset,
          key: JSON.stringify(changedSettings(schema, completeSettings(schema, preset))),
        }))
      : []
  );

  const chip =
    'cursor-pointer rounded-md border border-border px-2 py-1 text-[0.6875rem] text-foreground transition-colors hover:bg-muted';
</script>

<svelte:window
  onkeydown={event => {
    if (event.key === 'Escape') open = false;
  }}
/>

{#if schema}
  <!-- data-crazy-settings: the effects ignore the clicks made here -->
  <div class="relative" data-crazy-settings>
    <button
      onclick={() => (open = !open)}
      class="inline-flex h-6 w-6 cursor-pointer items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
      title={t('Adjust the theme')}
      aria-label={t('Adjust the theme')}
      aria-expanded={open}
    >
      <SlidersHorizontal size={14} />
    </button>

    <!-- Stays open while the interface is used, to see the effect of each setting -->
    {#if open}
      <div
        class="absolute right-0 top-[calc(100%+0.25rem)] z-50 flex max-h-[min(42rem,calc(100vh-6rem))] w-[19rem] max-w-[calc(100vw-1rem)] flex-col border border-border bg-popover text-xs text-popover-foreground"
        role="group"
        aria-label={t('Adjust the theme')}
      >
        <div class="flex items-center border-b border-border py-1.5 pl-3 pr-1.5">
          <span class="flex-1 font-semibold">{getThemeName(themeId)}</span>
          <button
            class="inline-flex h-6 w-6 cursor-pointer items-center justify-center text-muted-foreground hover:text-foreground"
            onclick={() => (open = false)}
            aria-label={t('Close')}
          >
            <X size={14} />
          </button>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto px-3 py-2">
          <div class="flex flex-wrap gap-1.5">
            {#each presets as { name, preset, key } (name)}
              <button
                class={cn(chip, key === current && 'bg-primary text-primary-foreground')}
                aria-pressed={key === current}
                onclick={() => presetCrazySettings(themeId, preset)}
              >
                {name}
              </button>
            {/each}
          </div>

          <div class="mt-2 flex flex-wrap gap-1.5 border-t border-border pt-2">
            {#each schema.actions as [method, label] (method)}
              <button class={chip} onclick={() => runCrazyAction(method)}>{label}</button>
            {/each}
          </div>

          {#each schema.groups as [title, rows], index (title)}
            <div class="mt-2 border-t border-border pt-1">
              <button
                class="flex w-full cursor-pointer items-center justify-between py-1.5 text-left font-semibold"
                aria-expanded={openGroup === index}
                onclick={() => (openGroup = openGroup === index ? -1 : index)}
              >
                {title}
                <ChevronDown
                  size={12}
                  class={cn('transition-transform', openGroup === index && 'rotate-180')}
                />
              </button>
              {#if openGroup === index}
                {#each rows as [key, label, , min, max, step, unit] (key)}
                  <label class="block pb-1.5 text-[0.6875rem]">
                    <span class="flex justify-between gap-2">
                      {label}
                      <span class="whitespace-nowrap tabular-nums text-muted-foreground">
                        {formatSetting(values[key], unit, max)}
                      </span>
                    </span>
                    <input
                      type="range"
                      class="block h-5 w-full cursor-pointer accent-primary"
                      {min}
                      {max}
                      {step}
                      value={values[key]}
                      oninput={event =>
                        changeCrazySettings(themeId, { [key]: Number(event.target.value) })}
                    />
                  </label>
                {/each}
              {/if}
            </div>
          {/each}
        </div>

        <div class="flex gap-1.5 border-t border-border px-3 py-2">
          <button class={cn(chip, 'flex-1')} onclick={() => shuffleCrazySettings(themeId)}>
            {t('Random')}
          </button>
          <button class={cn(chip, 'flex-1')} onclick={() => presetCrazySettings(themeId)}>
            {t('Reset')}
          </button>
        </div>
      </div>
    {/if}
  </div>
{/if}
