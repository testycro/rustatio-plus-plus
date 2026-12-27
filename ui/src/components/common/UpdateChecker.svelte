<script>
  // Updates of the desktop app. The mode chosen by the user (at first launch or in the
  // settings) decides: auto installs a new release at once, ask offers it, notify only tells,
  // off never checks. Checks run at launch, then every 12 hours.
  import { t } from '$lib/i18n/index.js';
  import { onMount, untrack } from 'svelte';
  import Button from '$lib/components/ui/button.svelte';
  import { devLog } from '$lib/core/devLog.js';
  import { fetchLatestRelease } from '$lib/core/latestRelease.js';
  import { isNewerVersion } from '$lib/core/versions.js';
  import { openExternal } from '$lib/core/openExternal.js';
  import { startUpdateSchedule } from '$lib/core/updateSchedule.js';
  import { effectiveMode, releaseNotesUrl } from '$lib/core/updateModes.js';
  import {
    desktopUpdates,
    desktopUpdateModes,
    isDesktop,
    isPortable,
  } from '$lib/core/desktopUpdateMode.svelte.js';
  import { X } from '@lucide/svelte';

  let updateAvailable = $state(false);
  let updateVersion = $state('');
  let currentVersion = $state('');
  let checking = $state(false);
  let installing = $state(false);
  let progress = $state(null);
  let error = $state('');
  let installMethod = $state('unknown');
  let downloadUrl = $state('');
  // Update object of the Tauri updater, kept to install without checking again
  let pending = $state.raw(null);
  // Only the check at launch shows that it is running: the ones every 12 hours stay silent
  let firstCheck = true;
  let ready = false;

  const mode = $derived(effectiveMode(desktopUpdates.mode, desktopUpdateModes));
  // Installed by the updater of the app (Windows, macOS, AppImage); .deb and .rpm packages
  // are downloaded for the package manager, the portable edition from the release page
  const selfInstall = $derived(installMethod === 'appimage' && pending !== null);
  const notesUrl = $derived(updateVersion ? releaseNotesUrl(updateVersion) : '');

  async function resolveLinuxPackageType() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const detected = await invoke('detect_linux_package_type');
      if (detected === 'rpm' || detected === 'deb') {
        return detected;
      }
    } catch (e) {
      console.error('Failed to detect Linux package type:', e);
    }

    return 'unknown';
  }

  async function detectInstallMethod() {
    if (isPortable) {
      installMethod = 'portable';
      return;
    }

    try {
      const { platform } = await import('@tauri-apps/plugin-os');
      const currentPlatform = platform();

      // Windows and macOS use native updater (MSI, NSIS, DMG, etc.)
      if (currentPlatform === 'windows' || currentPlatform === 'macos') {
        installMethod = 'appimage'; // Treat as auto-updatable
        return;
      }

      // On Linux, check the executable path to determine install method
      const { invoke } = await import('@tauri-apps/api/core');
      const exePath = String(await invoke('plugin:process|current_dir').catch(() => ''));

      // Check common installation paths
      if (exePath.includes('tmp/.mount_') || exePath.includes('AppImage')) {
        installMethod = 'appimage';
      } else if (exePath.includes('/usr/') || exePath.includes('/opt/')) {
        // Installed via package manager - try to detect which one
        installMethod = await resolveLinuxPackageType();
      } else {
        installMethod = 'unknown';
      }
    } catch (e) {
      console.error('Failed to detect install method:', e);
      // Default to auto-updatable on error (safer for Windows/macOS)
      installMethod = 'appimage';
    }
  }

  function found(version, current) {
    const isNew = version !== updateVersion;
    updateVersion = version;
    currentVersion = current;
    if (isNew) error = '';
    if (mode === 'auto' && selfInstall) {
      install();
    } else {
      updateAvailable = true;
    }
  }

  async function checkForUpdates() {
    if (!isDesktop || installing || mode === 'off') return;
    if (isPortable) {
      await checkLatestRelease();
      return;
    }

    checking = firstCheck;
    firstCheck = false;

    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const update = await check();

      if (update?.available) {
        // Each check holds a resource of the updater: free the previous one
        if (pending && pending !== update) {
          pending.close?.().catch(e => console.error('Failed to release update:', e));
        }
        pending = update;
        devLog('log', `Update available: ${update.currentVersion} -> ${update.version}`);
        // If not AppImage, prepare download URL for manual download
        if (installMethod !== 'appimage') {
          await prepareManualDownload(update.version);
        }
        found(update.version, update.currentVersion);
      } else {
        devLog('log', 'No updates available');
      }
    } catch (e) {
      console.error('Failed to check for updates:', e);

      // Check if this is the known Linux non-AppImage error
      const errorMsg = `${e}`;
      if (
        errorMsg.includes('updater on this Linux') ||
        errorMsg.includes('invalid updater binary format')
      ) {
        // This means running as .deb/.rpm on Linux - try manual update check
        devLog('log', 'Using manual update check for package installation');
        pending = null;
        await checkLatestRelease();
      }
    } finally {
      checking = false;
    }
  }

  // Version of the latest release, for the editions the updater does not handle
  async function checkLatestRelease() {
    try {
      const [{ getVersion }, latest] = await Promise.all([
        import('@tauri-apps/api/app'),
        fetchLatestRelease(),
      ]);
      const current = await getVersion();
      if (!isNewerVersion(latest.version, current)) return;
      if (isPortable) {
        downloadUrl = latest.url;
      } else {
        await prepareManualDownload(latest.version);
      }
      found(latest.version, current);
    } catch (e) {
      console.error('Failed to check for updates:', e);
    }
  }

  async function prepareManualDownload(version) {
    const { arch } = await import('@tauri-apps/plugin-os');
    const currentArch = arch();

    // Detect if system uses rpm or deb
    if (installMethod === 'unknown') {
      const detected = await resolveLinuxPackageType();
      installMethod = detected === 'unknown' ? 'deb' : detected;
    }

    // Build download URL based on install method
    const archString = currentArch === 'x86_64' ? 'amd64' : currentArch;

    if (installMethod === 'deb') {
      downloadUrl = `https://github.com/testycro/rustatio-plus-plus/releases/download/v${version}/Rustatio_${version}_${archString}.deb`;
    } else if (installMethod === 'rpm') {
      downloadUrl = `https://github.com/testycro/rustatio-plus-plus/releases/download/v${version}/Rustatio-${version}-1.x86_64.rpm`;
    }
  }

  async function install() {
    if (installing) return;

    // The portable edition and the Linux packages are updated outside the app
    if (!selfInstall) {
      if (downloadUrl) await openExternal(downloadUrl);
      return;
    }

    installing = true;
    updateAvailable = true;
    error = '';
    progress = null;
    let total = 0;
    let received = 0;

    try {
      const process = await import('@tauri-apps/plugin-process');
      await pending.download(event => {
        if (event.event === 'Started') {
          total = event.data.contentLength ?? 0;
        } else if (event.event === 'Progress') {
          received += event.data.chunkLength;
          progress = total ? Math.min(100, Math.floor((received * 100) / total)) : null;
        } else if (event.event === 'Finished') {
          progress = 100;
        }
      });
      // On Windows the installer ends the app at once: save the instances first
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('save_state_before_update').catch(e =>
        console.error('Failed to save the state before the update:', e)
      );
      await pending.install();

      devLog('log', 'Update downloaded and installed, relaunching...');
      await process.relaunch();
    } catch (e) {
      console.error('Failed to download and install update:', e);
      error = t('Failed to install update: {e}', { e });
      installing = false;
    }
  }

  function openNotes() {
    openExternal(notesUrl).catch(e => console.error('Failed to open the release notes:', e));
  }

  // Asked again at the next launch or after 12 hours
  function dismissUpdate() {
    updateAvailable = false;
  }

  // A new mode applies at once: off hides the alert, auto installs what was found, and leaving
  // off checks again
  let lastMode = null;
  $effect(() => {
    const current = mode;
    const previous = lastMode;
    lastMode = current;
    if (!ready || previous === null || current === previous) return;
    // Only the mode starts this: what the actions read must not run it again
    untrack(() => {
      if (current === 'off') {
        if (!installing) updateAvailable = false;
      } else if (current === 'auto' && updateVersion && selfInstall) {
        install();
      } else if (previous === 'off') {
        checkForUpdates();
      }
    });
  });

  // Check for updates at launch, then every 12 hours
  onMount(() => {
    if (!isDesktop) return undefined;
    let stop = () => {};
    let stopped = false;
    detectInstallMethod().then(() => {
      ready = true;
      if (!stopped) stop = startUpdateSchedule(checkForUpdates);
    });
    return () => {
      stopped = true;
      stop();
    };
  });
</script>

{#if isDesktop && updateAvailable && (mode !== 'off' || installing)}
  <div
    class="pointer-events-auto w-full border border-border bg-card p-3"
    role="alertdialog"
    aria-labelledby="app-update-title"
  >
    <div class="flex flex-col gap-3">
      <div class="flex items-start justify-between">
        <div>
          <h3 id="app-update-title" class="font-semibold text-foreground">
            {installing ? t('Installing the update') : t('Update Available')}
          </h3>
          <p class="text-sm text-muted-foreground mt-1">
            {t('Version {updateVersion} is available', { updateVersion })}
          </p>
          <p class="text-xs text-muted-foreground">
            {t('Current version: {currentVersion}', { currentVersion })}
          </p>
          {#if mode !== 'notify' && !installing}
            <button
              onclick={openNotes}
              class="mt-1 text-xs text-foreground underline underline-offset-2 hover:text-primary"
            >
              {t('Release notes')}
            </button>
          {/if}
        </div>
        {#if !installing}
          <button
            onclick={dismissUpdate}
            class="text-muted-foreground hover:text-foreground"
            aria-label={t('Dismiss')}
          >
            <X size={20} />
          </button>
        {/if}
      </div>

      {#if installing}
        <div class="flex flex-col gap-1">
          <div class="h-1.5 w-full overflow-hidden bg-muted">
            <div
              class="h-full bg-primary transition-[width]"
              style="width: {progress ?? 15}%"
            ></div>
          </div>
          <p class="text-xs text-muted-foreground">
            {progress === null
              ? t('Downloading...')
              : t('Downloading... {progress}%', { progress })}
            {t('Rustatio++ restarts by itself when it is done.')}
          </p>
        </div>
      {/if}

      {#if error}
        <p class="text-sm text-destructive">{error}</p>
      {/if}

      <div class="flex gap-2">
        {#if mode === 'notify' || installing}
          <Button onclick={openNotes} variant={installing ? 'outline' : 'default'} class="flex-1">
            {t('Release notes')}
          </Button>
        {:else}
          <Button onclick={install} class="flex-1">
            {#if installMethod === 'deb' || installMethod === 'rpm'}
              {t('Download (.{installMethod})', { installMethod })}
            {:else}
              {t('Update Now')}
            {/if}
          </Button>
        {/if}
        {#if !installing}
          <Button onclick={dismissUpdate} variant="outline">{t('Later')}</Button>
        {/if}
      </div>

      {#if !installing && (installMethod === 'deb' || installMethod === 'rpm') && mode !== 'notify'}
        <p class="text-xs text-muted-foreground">
          {t('The package will be downloaded. Install it with your package manager.')}
        </p>
      {:else if !installing && installMethod === 'portable'}
        <p class="text-xs text-muted-foreground">
          {t('Download the new ZIP and extract it over this folder: your data is kept.')}
        </p>
      {/if}
    </div>
  </div>
{/if}

{#if isDesktop && !updateAvailable && checking}
  <div class="pointer-events-auto border border-border bg-card p-3">
    <p class="text-sm text-muted-foreground">{t('Checking for updates...')}</p>
  </div>
{/if}
