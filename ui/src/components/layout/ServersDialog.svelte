<script>
  import { t } from '$lib/i18n/index.js';
  import { tick } from 'svelte';
  import { Loader2, Monitor, Pencil, Plus, Server, Trash2, X } from '@lucide/svelte';
  import { getRemoteServer, getServerVersion, testServer } from '$lib/api.js';
  import {
    listServers,
    normalizeServerUrl,
    removeServer,
    saveServer,
    setActiveServer,
  } from '$lib/core/servers.js';
  import { cn } from '$lib/core/utils.js';
  import Button from '$lib/components/ui/button.svelte';
  import Input from '$lib/components/ui/input.svelte';
  import Label from '$lib/components/ui/label.svelte';
  import BaseModal from '../common/BaseModal.svelte';
  import ConfirmDialog from '../common/ConfirmDialog.svelte';

  /* global __APP_VERSION__ */

  // Rustatio++ servers the desktop app can control, besides the instances of this computer
  let { isOpen = $bindable(false) } = $props();

  const activeId = getRemoteServer()?.id ?? null;
  const ICON_BUTTON =
    'inline-flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center text-muted-foreground transition-colors hover:bg-muted hover:text-foreground';
  const ROW = 'flex items-center gap-1 pr-2';

  let servers = $state(listServers());
  // Version answers by server address; missing while the first check runs
  let versions = $state({});
  // Server being added ({}) or edited, null while the list shows
  let editing = $state(null);
  let name = $state('');
  let url = $state('');
  let token = $state('');
  let problem = $state(null);
  let testing = $state(false);
  let removing = $state(null);
  // Bumped when the form closes, so a late connection test is ignored
  let attempt = 0;

  $effect(() => {
    if (isOpen) refreshServers();
    // Also on close, so a test still running cannot save and connect afterwards
    closeForm();
  });

  function refreshServers() {
    const saved = listServers();
    servers = saved;
    for (const { url: address } of saved) {
      getServerVersion(address).then(result => (versions[address] = result));
    }
  }

  function versionLabel(result) {
    if (!result) return '';
    if (!result.online) return t('Unreachable');
    return result.version ? `v${result.version}` : t('Unknown version');
  }

  // A fresh page load guarantees nothing from one backend leaks into the next. Instances of
  // this computer live in the Rust process and keep running.
  function connect(id) {
    if (id === activeId) return;
    setActiveServer(id);
    window.location.reload();
  }

  async function openForm(server) {
    name = server.name ?? '';
    url = server.url ?? '';
    token = server.token ?? '';
    problem = null;
    editing = server;
    await tick();
    document.getElementById('server-url')?.focus();
  }

  function closeForm() {
    attempt += 1;
    editing = null;
    testing = false;
  }

  async function backToList() {
    closeForm();
    await tick();
    document.getElementById('server-add')?.focus();
  }

  async function fail(next) {
    problem = next;
    await tick();
    document.getElementById(`server-${next.field}`)?.focus();
  }

  async function submit(event) {
    event.preventDefault();
    if (testing) return;
    problem = null;

    let address;
    try {
      address = normalizeServerUrl(url);
    } catch (error) {
      return fail({ field: 'url', message: error.message });
    }
    const { id } = editing;
    const isDuplicate = () =>
      listServers().some(server => server.url === address && server.id !== id);
    const duplicate = { field: 'url', message: t('This server is already in your list.') };
    if (isDuplicate()) return fail(duplicate);

    const secret = token.trim() || null;
    const changed = address !== editing.url || secret !== (editing.token ?? null);
    // Renaming must work while the server is offline
    if (changed) {
      const current = ++attempt;
      testing = true;
      const result = await testServer(address, secret);
      if (!isOpen || current !== attempt) return;
      testing = false;
      if (result.field) return fail(result);
      // The server may have redirected, e.g. from HTTP to HTTPS
      address = result.url;
      if (isDuplicate()) return fail(duplicate);
    }

    const saved = saveServer({
      id,
      name: name.trim() || new URL(address).host,
      url: address,
      token: secret,
    });
    if (!id) {
      connect(saved.id);
    } else if (id === activeId) {
      window.location.reload();
    } else {
      refreshServers();
      backToList();
    }
  }

  function confirmRemove() {
    const { id } = removing;
    removeServer(id);
    removing = null;
    if (id === activeId) {
      window.location.reload();
      return;
    }
    refreshServers();
    backToList();
  }
</script>

{#snippet summary(current, Icon, label, detail, version)}
  <span
    class={cn(
      'flex h-8 w-8 shrink-0 items-center justify-center border',
      current
        ? 'border-primary/40 bg-primary/15 text-primary'
        : 'border-border bg-muted text-muted-foreground'
    )}
  >
    <Icon size={15} aria-hidden="true" />
  </span>
  <span class="min-w-0 flex-1">
    <span class="flex items-baseline gap-1.5 text-xs">
      <span class="truncate font-medium text-foreground">{label}</span>
      <span class="shrink-0 text-[0.6875rem] tabular-nums text-muted-foreground">{version}</span>
    </span>
    <span class="block truncate text-[0.6875rem] text-muted-foreground" title={detail}>
      {detail}
    </span>
  </span>
  <span
    class={cn(
      'shrink-0 text-[0.6875rem] font-medium',
      current ? 'text-primary' : 'text-muted-foreground group-hover:text-foreground'
    )}
  >
    {current ? t('In use') : t('Switch')}
  </span>
{/snippet}

{#snippet backend(id, Icon, label, detail, version)}
  {#if id === activeId}
    <div aria-current="true" class="flex min-w-0 flex-1 items-center gap-2.5 p-2">
      {@render summary(true, Icon, label, detail, version)}
    </div>
  {:else}
    <button
      type="button"
      class="group flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 p-2 text-left -outline-offset-2 transition-colors hover:bg-muted/60"
      onclick={() => connect(id)}
    >
      {@render summary(false, Icon, label, detail, version)}
    </button>
  {/if}
{/snippet}

<BaseModal
  bind:open={isOpen}
  titleId="servers-title"
  closeOnBackdrop={!editing}
  panelClass="flex max-h-[85vh] flex-col"
>
  <div class="flex shrink-0 items-center gap-2 border-b border-border px-3 py-2">
    <h2
      id="servers-title"
      class="flex-1 text-xs font-semibold uppercase tracking-wider text-foreground"
    >
      {editing
        ? editing.id
          ? t('Edit {name}', { name: editing.name })
          : t('Add a server')
        : t('Servers')}
    </h2>
    <button
      type="button"
      class={ICON_BUTTON}
      aria-label={t('Close servers')}
      onclick={() => (isOpen = false)}
    >
      <X size={14} aria-hidden="true" />
    </button>
  </div>

  {#if editing}
    <form onsubmit={submit} novalidate class="space-y-3 overflow-y-auto p-3">
      <div>
        <Label for="server-url" class="mb-1.5 block">{t('Address')}</Label>
        <Input
          id="server-url"
          bind:value={url}
          placeholder="http://192.168.1.10:8080"
          inputmode="url"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          readonly={testing}
          aria-required="true"
          aria-invalid={problem?.field === 'url'}
          aria-describedby={problem?.field === 'url' ? 'server-url-error' : undefined}
        />
        {#if problem?.field === 'url'}
          <p id="server-url-error" role="alert" class="mt-1.5 text-xs text-stat-leecher">
            {problem.message}
          </p>
        {/if}
      </div>

      <div>
        <Label for="server-token" class="mb-1.5 block">{t('Access token')}</Label>
        <Input
          id="server-token"
          type="password"
          bind:value={token}
          autocomplete="off"
          readonly={testing}
          aria-invalid={problem?.field === 'token'}
          aria-describedby={problem?.field === 'token'
            ? 'server-token-error server-token-help'
            : 'server-token-help'}
        />
        {#if problem?.field === 'token'}
          <p id="server-token-error" role="alert" class="mt-1.5 text-xs text-stat-leecher">
            {problem.message}
          </p>
        {/if}
        <p id="server-token-help" class="mt-1.5 text-[0.6875rem] text-muted-foreground">
          {t(
            "The server's AUTH_TOKEN. Leave empty if it has none. Saved unencrypted on this computer."
          )}
        </p>
      </div>

      <div>
        <Label for="server-name" class="mb-1.5 block">{t('Name (optional)')}</Label>
        <Input
          id="server-name"
          bind:value={name}
          placeholder={t('Home server')}
          autocomplete="off"
          readonly={testing}
        />
      </div>

      <p class="text-[0.6875rem] text-muted-foreground">
        {t(
          'Over the internet, use an HTTPS address or a VPN: over plain HTTP the token travels unencrypted.'
        )}
      </p>

      <div class="flex justify-end gap-2 pt-1">
        <Button size="sm" variant="secondary" onclick={backToList}>{t('Cancel')}</Button>
        <Button size="sm" type="submit" aria-disabled={testing}>
          {#if testing}
            <Loader2 size={13} class="animate-spin motion-reduce:animate-none" aria-hidden="true" />
          {/if}
          <span aria-live="polite">
            {testing ? t('Connecting…') : editing.id ? t('Save') : t('Add and connect')}
          </span>
        </Button>
      </div>
    </form>
  {:else}
    <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2">
      <li class={cn(ROW, activeId === null && 'bg-selected')}>
        {@render backend(
          null,
          Monitor,
          t('This computer'),
          t('Instances run in this app'),
          `v${__APP_VERSION__}`
        )}
        {#if servers.length > 0}
          <!-- Keeps the status column aligned with the rows that can be edited -->
          <span class="w-15 shrink-0"></span>
        {/if}
      </li>
      {#each servers as server (server.id)}
        <li class={cn(ROW, server.id === activeId && 'bg-selected')}>
          {@render backend(
            server.id,
            Server,
            server.name,
            server.url,
            versionLabel(versions[server.url])
          )}
          <button
            type="button"
            class={ICON_BUTTON}
            aria-label={t('Edit {name}', { name: server.name })}
            title={t('Edit')}
            onclick={() => openForm(server)}
          >
            <Pencil size={13} aria-hidden="true" />
          </button>
          <button
            type="button"
            class={cn(ICON_BUTTON, 'hover:text-stat-danger')}
            aria-label={t('Remove {name}', { name: server.name })}
            title={t('Remove')}
            onclick={() => (removing = server)}
          >
            <Trash2 size={13} aria-hidden="true" />
          </button>
        </li>
      {/each}
    </ul>
    <div class="flex shrink-0 items-center gap-3 border-t border-border px-3 py-2.5">
      <p class="flex-1 text-[0.6875rem] text-muted-foreground">
        {t('Instances keep running when you switch.')}
      </p>
      <Button id="server-add" size="sm" variant="secondary" onclick={() => openForm({})}>
        <Plus size={13} aria-hidden="true" />
        {t('Add server')}
      </Button>
    </div>
  {/if}
</BaseModal>

<ConfirmDialog
  open={removing !== null}
  title={t('Remove server?')}
  message={t(
    '"{name}" and its saved token are removed from this app. The server and its instances keep running.',
    { name: removing?.name ?? '' }
  )}
  confirmLabel={t('Remove')}
  kind="danger"
  onCancel={() => (removing = null)}
  onConfirm={confirmRemove}
/>
