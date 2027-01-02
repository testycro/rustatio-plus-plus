<script>
  import { t } from '$lib/i18n/index.js';
  import { Menu, Settings, ChevronDown, Check, Monitor, Server } from '@lucide/svelte';
  import { getRemoteServer, remoteConnected } from '$lib/api.js';
  import Github from '../common/Github.svelte';
  import { cn } from '$lib/core/utils.js';
  import CrazySettings from './CrazySettings.svelte';
  import ThemeIcon from '../common/ThemeIcon.svelte';
  import DownloadButton from '../common/DownloadButton.svelte';
  import {
    THEMES,
    THEME_CATEGORIES,
    getTheme,
    getShowThemeDropdown,
    toggleThemeDropdown,
    selectTheme,
    getThemeName,
  } from '$lib/themes/themeStore.svelte.js';

  let {
    onToggleSidebar = () => {},
    onOpenSettings = () => {},
    onOpenServers = () => {},
  } = $props();

  const repository = 'https://github.com/testycro/rustatio-plus-plus';
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  // Remote server the desktop app controls, or null for the instances of this computer
  const remote = getRemoteServer();
</script>

<svelte:window
  onkeydown={event => event.key === 'Escape' && getShowThemeDropdown() && toggleThemeDropdown()}
/>

<header class="flex h-9 shrink-0 items-center gap-2 border-b border-border bg-card px-2">
  <!-- Mobile menu -->
  <button
    class="inline-flex h-6 w-6 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground lg:hidden cursor-pointer"
    onclick={onToggleSidebar}
    aria-label={t('Toggle menu')}
  >
    <Menu size={15} />
  </button>

  <!-- Identity -->
  <div class="flex min-w-0 items-center gap-2">
    <img src="favicon-32x32.png" alt="Rustatio++" width="16" height="16" class="flex-shrink-0" />
    <span class="truncate text-xs font-semibold text-foreground">Rustatio++</span>
    <span class="hidden truncate text-[0.625rem] text-muted-foreground md:inline">
      {t('BitTorrent ratio faker')}
    </span>
  </div>

  <!-- Which backend the desktop app controls -->
  {#if isTauri}
    <button
      class="inline-flex h-6 min-w-0 cursor-pointer items-center gap-1.5 border border-border px-2 text-[0.6875rem] text-foreground transition-colors hover:bg-muted"
      onclick={onOpenServers}
      title={remote
        ? t('Connected to {url}', { url: remote.url })
        : t('Instances run on this computer')}
      aria-haspopup="dialog"
    >
      {#if remote}
        <Server size={12} class="shrink-0 text-primary" aria-hidden="true" />
      {:else}
        <Monitor size={12} class="shrink-0 text-muted-foreground" aria-hidden="true" />
      {/if}
      <span class="sr-only">{t('Server:')}</span>
      <span class="max-w-48 truncate">{remote?.name ?? t('This computer')}</span>
      <ChevronDown size={11} class="shrink-0 text-muted-foreground" aria-hidden="true" />
    </button>
    <span role="status" class="truncate text-[0.6875rem] text-stat-ratio">
      {$remoteConnected ? '' : t('Connection lost, reconnecting…')}
    </span>
  {/if}

  <!-- Global actions -->
  <div class="ml-auto flex items-center gap-0.5">
    {#if !isTauri}
      <div class="hidden sm:block">
        <DownloadButton />
      </div>
      <span class="mx-1 hidden h-3 w-px bg-border sm:block" aria-hidden="true"></span>
    {/if}

    <a
      href={repository}
      target="_blank"
      rel="noopener noreferrer"
      class="inline-flex h-6 w-6 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
      title={t('View Rustatio++ on GitHub')}
      aria-label={t('GitHub repository')}
    >
      <Github size={14} />
    </a>

    <button
      class="inline-flex h-6 w-6 items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground cursor-pointer"
      onclick={onOpenSettings}
      title={t('Settings')}
      aria-label={t('Open settings')}
    >
      <Settings size={14} />
    </button>

    <!-- Theme selector -->
    <div class="relative theme-selector">
      <button
        onclick={toggleThemeDropdown}
        class="inline-flex h-6 items-center gap-1 px-1 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground cursor-pointer"
        title={t('Theme: {getThemeName}', { getThemeName: getThemeName(getTheme()) })}
        aria-label={t('Toggle theme menu')}
      >
        <ThemeIcon theme={getTheme()} />
        <ChevronDown
          size={11}
          class={cn('transition-transform', getShowThemeDropdown() && 'rotate-180')}
        />
      </button>

      {#if getShowThemeDropdown()}
        <div
          class="absolute right-0 top-[calc(100%+0.25rem)] z-50 max-h-[26.25rem] min-w-[13.125rem] overflow-y-auto border border-border bg-popover p-1 text-popover-foreground"
        >
          {#each Object.entries(THEME_CATEGORIES) as [categoryId, category] (categoryId)}
            <div
              class="px-2 py-1 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground {categoryId !==
              'default'
                ? 'mt-1 border-t border-border pt-1.5'
                : ''}"
            >
              {category.name}
            </div>

            {#each category.themes as themeId (themeId)}
              {@const themeOption = THEMES[themeId]}
              <button
                class="flex w-full items-center gap-2 px-2 py-1.5 text-left transition-colors cursor-pointer {getTheme() ===
                themeOption.id
                  ? 'bg-primary/15 text-foreground'
                  : 'text-muted-foreground hover:bg-muted hover:text-foreground'}"
                onclick={() => selectTheme(themeOption.id)}
              >
                <ThemeIcon theme={themeOption.id} />
                <span class="flex-1 text-xs">{themeOption.name}</span>
                {#if getTheme() === themeOption.id}
                  <Check size={12} strokeWidth={2.5} />
                {/if}
              </button>
            {/each}
          {/each}
        </div>
      {/if}
    </div>

    <CrazySettings />
  </div>
</header>
