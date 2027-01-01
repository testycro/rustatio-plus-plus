<script>
  import { t, LANGUAGES, getLanguagePreference, setLanguage } from '$lib/i18n/index.js';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { api, getRunMode } from '$lib/api.js';
  import {
    THEMES,
    getTheme,
    getLightTheme,
    getDarkTheme,
    selectTheme,
    selectLightTheme,
    selectDarkTheme,
  } from '$lib/themes/themeStore.svelte.js';
  import ThemeSelect from '../common/ThemeSelect.svelte';
  import { ZOOM_MAX, ZOOM_MIN, zoomPercent } from '$lib/core/zoom.js';
  import { getZoom, resetZoom, zoomIn, zoomOut } from '$lib/core/zoomStore.svelte.js';
  import { Monitor, ZoomIn, ZoomOut } from '@lucide/svelte';
  import PeerSharingSettings from '../layout/PeerSharingSettings.svelte';
  import UpdatesSection from './UpdatesSection.svelte';

  let { peerSharingUnlocked = false } = $props();

  // Theme picker options, split by tone for the automatic light/dark pair
  const allThemeIds = Object.keys(THEMES);
  const lightThemeIds = Object.values(THEMES)
    .filter(info => info.isDark === false)
    .map(info => info.id);
  const darkThemeIds = Object.values(THEMES)
    .filter(info => info.isDark === true)
    .map(info => info.id);

  // Check if running in Tauri
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

  // Interface zoom (global app preference)
  const isMac =
    typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);
  const modifierLabel = isMac ? '⌘' : 'Ctrl';
  let zoomValue = $derived(getZoom());
  let zoomPct = $derived(zoomPercent(zoomValue));

  // Log level state (stored in localStorage)
  const LOG_LEVEL_KEY = 'rustatio-log-level';
  let logLevel = $state(localStorage.getItem(LOG_LEVEL_KEY) || 'info');

  function saveLogLevel(level) {
    logLevel = level;
    localStorage.setItem(LOG_LEVEL_KEY, level);
    api.setLogLevel(level);
  }

  // Window Close Behavior state
  const CLOSE_BEHAVIOR_KEY = 'rustatio-close-behavior';
  function getCloseBehavior() {
    return localStorage.getItem(CLOSE_BEHAVIOR_KEY) || 'prompt';
  }

  let closeBehavior = $state(getCloseBehavior());

  function saveCloseBehavior(behavior) {
    closeBehavior = behavior;
    localStorage.setItem(CLOSE_BEHAVIOR_KEY, behavior);
  }
</script>

<!-- General Settings Tab -->
<div class="space-y-3">
  <p class="text-[0.6875rem] text-muted-foreground">
    {t('Configure general application settings.')}
  </p>

  <!-- Log Level Section -->
  <div class="border border-border p-3">
    <h3
      class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Log level')}
    </h3>
    <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
      {t(
        'Set the verbosity of logs displayed in the console. Higher levels show more detailed information for debugging.'
      )}
    </p>
    <div class="flex items-center gap-4">
      <label for="logLevel" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
        {t('Level')}
      </label>
      <Dropdown
        id="logLevel"
        value={logLevel}
        onchange={e => saveLogLevel(e.target.value)}
        class="h-8 w-40 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none"
      >
        <option value="error">{t('Error')}</option>
        <option value="warn">{t('Warning')}</option>
        <option value="info">{t('Info')}</option>
        <option value="debug">{t('Debug')}</option>
        <option value="trace">{t('Trace')}</option>
      </Dropdown>
    </div>
    <div class="mt-3 text-xs text-muted-foreground space-y-1">
      <p><strong>{t('Error:')}</strong> {t('Only critical errors')}</p>
      <p><strong>{t('Warning:')}</strong> {t('Errors and warnings')}</p>
      <p><strong>{t('Info:')}</strong> {t('General information (default)')}</p>
      <p><strong>{t('Debug:')}</strong> {t('Detailed debugging information')}</p>
      <p>
        <strong>{t('Trace:')}</strong>
        {t('Very verbose, includes all internal operations')}
      </p>
    </div>
    <p class="mt-3 text-xs text-muted-foreground italic">
      {getRunMode() === 'server'
        ? t(
            'Note: this filters the logs shown in this browser. The server only sends those its RUST_LOG variable allows.'
          )
        : t('Note: Log level changes apply to the backend.')}
    </p>
  </div>

  <UpdatesSection />

  <!-- Window Behavior Section (Tauri only) -->
  {#if isTauri}
    <div class="border border-border p-3">
      <h3
        class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
      >
        {t('Window Behavior')}
      </h3>
      <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
        {t('Choose the action that occurs when you click the window close button.')}
      </p>
      <div class="flex items-center gap-4">
        <label for="closeBehavior" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
          {t('On Close')}
        </label>
        <Dropdown
          id="closeBehavior"
          value={closeBehavior}
          onchange={e => saveCloseBehavior(e.target.value)}
          class="h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none w-56"
        >
          <option value="prompt">{t('Ask every time')}</option>
          <option value="tray">{t('Minimize to tray')}</option>
          <option value="quit">{t('Quit application')}</option>
        </Dropdown>
      </div>
      <div class="mt-3 text-xs text-muted-foreground space-y-1">
        <p><strong>{t('Ask every time:')}</strong> {t('Show a prompt to choose action')}</p>
        <p>
          <strong>{t('Minimize to tray:')}</strong>
          {t('Keep app running in background')}
        </p>
        <p>
          <strong>{t('Quit application:')}</strong>
          {t('Completely close the application')}
        </p>
      </div>
    </div>
  {/if}

  <!-- Language Section -->
  <div class="border border-border p-3">
    <h3
      class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Language')}
    </h3>
    <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
      {t('Interface language. The page reloads when you change it.')}
    </p>
    <div class="flex items-center gap-4">
      <label for="languageSelect" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
        {t('Language')}
      </label>
      <Dropdown
        id="languageSelect"
        value={getLanguagePreference()}
        onchange={e => setLanguage(e.target.value)}
        class="h-8 border border-input bg-background px-2.5 text-xs text-foreground focus:border-ring focus:outline-none w-56"
      >
        <option value="auto">{t('Automatic (browser language)')}</option>
        {#each LANGUAGES as language (language.code)}
          <option value={language.code}>{language.name}</option>
        {/each}
      </Dropdown>
    </div>
  </div>

  <!-- Theme Section -->
  <div class="border border-border p-3">
    <h3
      class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Theme')}
    </h3>
    <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
      {t('Choose your preferred color theme.')}
    </p>
    <div class="flex items-center gap-4">
      <label for="themeSelect" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
        {t('Theme')}
      </label>
      <ThemeSelect
        id="themeSelect"
        class="w-56"
        value={getTheme()}
        themes={allThemeIds}
        onchange={selectTheme}
      />
    </div>
    <p class="mt-3 text-xs text-muted-foreground">
      {THEMES[getTheme()]?.description || ''}
    </p>
    <p class="mt-3 mb-2 text-[0.6875rem] text-muted-foreground">
      {t(
        'Automatic light and dark pair, applied when Theme is Automatic (follows your OS preference). Changing either one switches Theme to Automatic; picking a theme above updates both to its family counterparts.'
      )}
    </p>
    <div class="flex items-center gap-4">
      <label for="lightThemeSelect" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
        {t('Light')}
      </label>
      <ThemeSelect
        id="lightThemeSelect"
        class="w-56"
        label={t('Light theme')}
        value={getLightTheme()}
        themes={lightThemeIds}
        onchange={selectLightTheme}
      />
    </div>
    <div class="mt-2 flex items-center gap-4">
      <label for="darkThemeSelect" class="min-w-[3.75rem] text-[0.6875rem] text-muted-foreground">
        {t('Dark')}
      </label>
      <ThemeSelect
        id="darkThemeSelect"
        class="w-56"
        label={t('Dark theme')}
        value={getDarkTheme()}
        themes={darkThemeIds}
        onchange={selectDarkTheme}
      />
    </div>
  </div>

  <!-- Interface Section -->
  <div class="border border-border p-3">
    <h3
      class="mb-1.5 text-[0.625rem] font-semibold uppercase tracking-[0.14em] text-muted-foreground"
    >
      {t('Interface')}
    </h3>
    <p class="mb-2.5 text-[0.6875rem] text-muted-foreground">
      {t('Scale the whole interface up or down.')}
    </p>
    <div class="flex items-center gap-4">
      <span
        class="flex min-w-[3.75rem] items-center gap-1.5 text-[0.6875rem] text-muted-foreground"
      >
        <Monitor size={12} />
        {t('Zoom')}
      </span>
      <div class="flex items-center gap-1">
        <button
          type="button"
          class="flex h-6 w-6 cursor-pointer items-center justify-center border border-border text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
          onclick={zoomOut}
          disabled={zoomValue <= ZOOM_MIN}
          title={t('Zoom out')}
          aria-label={t('Zoom out')}
        >
          <ZoomOut size={12} />
        </button>
        <span
          class="w-10 text-center text-xs font-semibold tabular-nums text-foreground"
          title={t('Interface zoom')}
        >
          {zoomPct}%
        </span>
        <button
          type="button"
          class="flex h-6 w-6 cursor-pointer items-center justify-center border border-border text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
          onclick={zoomIn}
          disabled={zoomValue >= ZOOM_MAX}
          title={t('Zoom in')}
          aria-label={t('Zoom in')}
        >
          <ZoomIn size={12} />
        </button>
        <button
          type="button"
          class="ml-1 h-6 cursor-pointer border border-border px-2 text-[0.625rem] text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-40"
          onclick={resetZoom}
          disabled={zoomPct === 100}
          title={t('Reset zoom to 100%')}
        >
          {t('Reset')}
        </button>
      </div>
    </div>
    <p class="mt-2 text-[0.625rem] leading-4 text-muted-foreground">
      {t(
        'Shortcuts: {modifierLabel} + / {modifierLabel2} − · {modifierLabel3} + wheel · {modifierLabel4} 0 resets.',
        {
          modifierLabel,
          modifierLabel2: modifierLabel,
          modifierLabel3: modifierLabel,
          modifierLabel4: modifierLabel,
        }
      )}
    </p>
  </div>

  <PeerSharingSettings unlocked={peerSharingUnlocked} />
</div>
