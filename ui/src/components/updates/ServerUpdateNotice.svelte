<script>
  // Updates of the server behind the UI. The server looks for releases itself (at startup, then
  // every 12 hours) and, as a standalone binary, can install them: at once in "auto" mode, on
  // request in "ask" mode. In Docker, or with notify mode, it only tells. The alert shows at
  // launch and after each 12-hour check; an installation in progress is always shown.
  import { onMount } from 'svelte';
  import { X } from '@lucide/svelte';
  import { t } from '$lib/i18n/index.js';
  import {
    getCurrentServerVersion,
    getRemoteServer,
    getServerUpdate,
    installServerUpdate,
  } from '$lib/api.js';
  import Button from '$lib/components/ui/button.svelte';
  import { fetchLatestRelease } from '$lib/core/latestRelease.js';
  import { isNewerVersion } from '$lib/core/versions.js';
  import { openExternal } from '$lib/core/openExternal.js';
  import { startUpdateSchedule } from '$lib/core/updateSchedule.js';
  import { onServerUpdateStatus } from '$lib/core/serverUpdateEvents.js';

  // One command per line: a line break inside `up -d` would read as two words
  const DOCKER_COMMAND = 'docker compose pull\ndocker compose up -d';
  const WATCH_INTERVAL_MS = 5 * 60 * 1000;
  const INSTALL_POLL_MS = 2000;
  // Longest time the server may stay silent while it restarts
  const RESTART_TIMEOUT_MS = 3 * 60 * 1000;
  const WORKING = ['downloading', 'verifying', 'restarting'];

  let status = $state(null);
  let visible = $state(false);
  let installing = $state(false);
  // Problem seen by this page (the server's own error comes with its status)
  let error = $state('');
  // Version of the server when the page loaded: a new one means it restarted updated
  let loadedVersion = null;
  // Following an installation; `deadline` is set while the server does not answer
  let following = false;
  let deadline = 0;
  // Until then, an idle answer does not end the follow: the server is about to start
  let graceUntil = 0;
  let timer;
  let disposed = false;

  const working = $derived(installing || WORKING.includes(status?.phase));
  const shownError = $derived(error || (status?.phase === 'failed' ? status.error : ''));
  const showInstall = $derived(
    status?.installable && (status.mode === 'ask' || status.mode === 'auto') && !working
  );
  const stage = $derived(
    status?.phase === 'verifying'
      ? t('Checking the new version...')
      : status?.phase === 'restarting'
        ? t('Saving the state and restarting the server...')
        : t('Downloading the new version...')
  );

  function apply(next) {
    loadedVersion ??= next.current;
    if (next.current !== loadedVersion) {
      if (!getRemoteServer()) {
        // Restarted with the new version: load its interface
        window.location.reload();
        return;
      }
      // The desktop app keeps its own interface
      loadedVersion = next.current;
    }
    status = next;
    if (WORKING.includes(next.phase)) {
      visible = true;
      // Still in progress: an earlier "could not confirm" no longer applies
      if (!installing) error = '';
      watchInstall();
    }
  }

  // Servers older than these updates: compare with the latest release and only tell
  async function legacyCheck() {
    const [current, latest] = await Promise.all([getCurrentServerVersion(), fetchLatestRelease()]);
    if (!current || !isNewerVersion(latest.version, current)) {
      visible = false;
      return;
    }
    status = {
      current,
      latest: latest.version,
      notes_url: latest.url,
      deployment: 'unknown',
      self_update: false,
      installable: false,
      mode: 'notify',
      phase: 'idle',
    };
    visible = true;
  }

  // At launch and every 12 hours: show the alert when a release is out
  async function check() {
    const next = await getServerUpdate();
    if (next === null) {
      await legacyCheck();
      return;
    }
    // A new release: what went wrong with the previous one no longer applies
    if (next.latest !== status?.latest && !installing) error = '';
    apply(next);
    visible = Boolean(next.latest) && next.mode !== 'off';
  }

  // Every 5 minutes: notice a release the server just found (it checks at startup, then every
  // 12 hours), an automatic installation, or a restart into a new version
  async function watch() {
    const next = await getServerUpdate().catch(() => null);
    if (disposed) return;
    if (next) {
      const discovered = Boolean(next.latest) && next.latest !== status?.latest;
      apply(next);
      if (discovered && next.mode !== 'off') {
        error = '';
        visible = true;
      }
    }
    if (!following) schedule(watch, WATCH_INTERVAL_MS);
  }

  function schedule(fn, delay) {
    clearTimeout(timer);
    if (!disposed) timer = setTimeout(fn, delay);
  }

  function watchInstall(grace = 0) {
    following = true;
    graceUntil = Math.max(graceUntil, Date.now() + grace);
    schedule(pollInstall, INSTALL_POLL_MS);
  }

  function stopFollowing() {
    following = false;
    installing = false;
    deadline = 0;
    schedule(watch, WATCH_INTERVAL_MS);
  }

  async function pollInstall() {
    // The server does not answer while it restarts. Downloads have their own time limit on the
    // server, so only a silence is limited here.
    const next = await getServerUpdate().catch(() => null);
    if (disposed) return;
    if (next) {
      deadline = 0;
      apply(next);
      if (!WORKING.includes(next.phase) && Date.now() < graceUntil && next.installable) {
        schedule(pollInstall, INSTALL_POLL_MS);
        return;
      }
      if (!WORKING.includes(next.phase)) {
        if (next.phase === 'failed' && !next.error) {
          error = t('Server update failed. Check the server logs and try again.');
        }
        stopFollowing();
        return;
      }
    } else {
      deadline ||= Date.now() + RESTART_TIMEOUT_MS;
      if (Date.now() >= deadline) {
        error = t('Could not confirm the update. Check the server logs and reload this page.');
        // The last answer still says "restarting": no longer true
        if (status) status = { ...status, phase: 'failed', installable: false };
        stopFollowing();
        return;
      }
    }
    schedule(pollInstall, INSTALL_POLL_MS);
  }

  async function install() {
    if (!status?.latest) return;
    error = '';
    installing = true;
    try {
      apply(await installServerUpdate(status.latest));
      watchInstall();
    } catch (e) {
      // Already started (automatic mode, or another page): follow it
      const next = await getServerUpdate().catch(() => null);
      if (next) apply(next);
      if (next && WORKING.includes(next.phase)) return;
      stopFollowing();
      error = t('Could not start the update: {e}', { e: e?.message ?? e });
    }
  }

  function openNotes() {
    const url = status?.notes_url;
    if (url) openExternal(url).catch(e => console.error('Failed to open the release notes:', e));
  }

  // Asked again at the next launch or after 12 hours
  function later() {
    visible = false;
  }

  onMount(() => {
    const stopSchedule = startUpdateSchedule(check);
    const stopListening = onServerUpdateStatus(next => {
      if (!next) return;
      apply(next);
      if (next.mode === 'off') visible = false;
      // Switched to automatic with a release waiting: the server installs it now
      if (next.mode === 'auto' && next.installable) watchInstall(30 * 1000);
    });
    schedule(watch, WATCH_INTERVAL_MS);
    return () => {
      disposed = true;
      clearTimeout(timer);
      stopSchedule();
      stopListening();
    };
  });
</script>

{#if (visible || working) && status?.latest}
  <div
    class="pointer-events-auto w-full border border-border bg-card p-3"
    role="alertdialog"
    aria-labelledby="server-update-title"
  >
    <div class="flex flex-col gap-3">
      <div class="flex items-start justify-between gap-2">
        <div>
          <h3 id="server-update-title" class="font-semibold text-foreground">
            {working ? t('Updating the server') : t('Server update available')}
          </h3>
          <p class="mt-1 text-sm text-muted-foreground">
            {t('Version {latestVersion} of the server is available', {
              latestVersion: status.latest,
            })}
          </p>
          <p class="text-xs text-muted-foreground">
            {t('Server version: {currentVersion}', { currentVersion: status.current })}
          </p>
          {#if showInstall}
            <button
              onclick={openNotes}
              class="mt-1 text-xs text-foreground underline underline-offset-2 hover:text-primary"
            >
              {t('Release notes')}
            </button>
          {/if}
        </div>
        {#if !working}
          <button
            onclick={later}
            class="text-muted-foreground hover:text-foreground"
            aria-label={t('Dismiss')}
          >
            <X size={20} />
          </button>
        {/if}
      </div>

      {#if working}
        <div class="flex flex-col gap-1">
          <div class="h-1.5 w-full overflow-hidden bg-muted">
            <div class="h-full w-1/3 animate-pulse bg-primary"></div>
          </div>
          <p class="text-xs text-muted-foreground">{stage}</p>
          <p class="text-xs text-muted-foreground">
            {t('This page reloads by itself once the server is back.')}
          </p>
        </div>
      {:else if !showInstall}
        <div class="flex flex-col gap-1 text-xs text-muted-foreground">
          {#if status.deployment === 'docker' || status.deployment === 'unknown'}
            <p>{t('With Docker, run next to your compose file:')}</p>
            <code
              class="select-all whitespace-pre overflow-x-auto border border-border bg-muted px-2 py-1 text-foreground"
            >
              {DOCKER_COMMAND}
            </code>
          {/if}
          {#if status.deployment !== 'docker'}
            <p>{t('With the standalone binary, replace it with the one of the new release.')}</p>
          {/if}
        </div>
      {:else}
        <p class="text-xs text-muted-foreground">
          {t('The server restarts after the installation: running instances start again.')}
        </p>
      {/if}

      {#if shownError}
        <p class="text-sm text-destructive">{shownError}</p>
      {/if}

      <div class="flex gap-2">
        {#if showInstall}
          <Button onclick={install} class="flex-1">{t('Install and restart')}</Button>
        {:else}
          <Button onclick={openNotes} variant={working ? 'outline' : 'default'} class="flex-1">
            {t('Release notes')}
          </Button>
        {/if}
        {#if !working}
          <Button onclick={later} variant="outline">{t('Later')}</Button>
        {/if}
      </div>
    </div>
  </div>
{/if}
