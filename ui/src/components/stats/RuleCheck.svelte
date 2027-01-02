<script>
  import { t } from '$lib/i18n/index.js';
  import { onDestroy, onMount } from 'svelte';
  import Button from '$lib/components/ui/button.svelte';
  import { api } from '$lib/api.js';
  import { instanceActions } from '$lib/core/instanceStore.js';
  import { viewMode } from '$lib/grid/gridStore.js';
  import { formatLongDuration } from '$lib/core/format.js';
  import { cn } from '$lib/core/utils.js';
  import { daemonRequest } from '$lib/daemon/daemonApi.js';
  import {
    describeExample,
    describeFinding,
    describePath,
    describePreview,
    describeThresholds,
  } from '$lib/stats/ruleCheck.js';
  import { ChevronRight, CircleCheck, Info, RefreshCw, TriangleAlert } from '@lucide/svelte';

  // Prototype: conflicts and inconsistencies of the daemon rules. Read only.
  let result = $state.raw(null);
  let error = $state('');
  let loading = $state(false);
  // No daemon in this installation: nothing to show
  let absent = $state(false);

  async function load() {
    if (loading) return;
    loading = true;
    try {
      const { ok, status, data } = await daemonRequest('/rules/check');
      absent = status === 404 || status === 503;
      if (ok && data?.report) {
        result = data;
        error = '';
        follow(data.full_check);
      } else {
        error = data?.error || `HTTP ${status}`;
      }
    } catch (failure) {
      error = failure?.message || String(failure);
    } finally {
      loading = false;
    }
  }

  onMount(load);

  // The full check runs in the daemon: it goes on when this page is closed
  let full = $state.raw(null);
  let fullError = $state('');
  let starting = $state(false);
  let timer;
  let closed = false;

  function follow(status) {
    clearTimeout(timer);
    full = status ?? null;
    if (full?.state === 'running' && !closed) timer = setTimeout(() => askFull(), 1000);
  }

  async function askFull(action = '') {
    try {
      const { ok, status, data } = await daemonRequest(
        `/rules/check/full${action === 'stop' ? '/stop' : ''}`,
        { method: action ? 'POST' : 'GET' }
      );
      if (!ok) throw new Error(data?.error || `HTTP ${status}`);
      fullError = '';
      if (action === 'stop') {
        follow(null);
      } else {
        // Started again since, the daemon has forgotten it
        const lost = full?.state === 'running' && data.state === 'none';
        follow(lost ? { state: 'failed' } : data);
      }
    } catch (failure) {
      fullError = failure?.message || String(failure);
      // It may still be running: asked again
      if (!action && !closed) timer = setTimeout(() => askFull(), 5000);
    }
  }

  const duration = seconds =>
    seconds < 60
      ? t('{seconds} s', { seconds: Math.max(1, seconds) })
      : formatLongDuration(seconds);

  async function startFull() {
    starting = true;
    clearTimeout(timer);
    await askFull('start');
    starting = false;
  }

  function stopFull() {
    clearTimeout(timer);
    return askFull('stop');
  }

  onDestroy(() => {
    closed = true;
    clearTimeout(timer);
  });

  let openError = $state('');

  async function openTorrent({ id, name }) {
    openError = '';
    try {
      // Read again: the daemon may have deleted it since the check
      const list = await api.listInstances();
      const found = list?.find(instance => String(instance.id) === String(id));
      if (!found) {
        openError = t('{name} does not exist any more.', { name });
        return;
      }
      const opened = await instanceActions.ensureInstance(id, null, found);
      instanceActions.selectInstance(opened ?? id);
      viewMode.set('standard');
    } catch (failure) {
      openError = failure?.message || String(failure);
    }
  }

  let ruleText = $derived(new Map(result?.report.rules.map(rule => [rule.number, rule.text])));
  let findings = $derived(result?.report.findings ?? []);
  // What the full check found replaces the quick one
  let stopCheck = $derived(full?.state === 'done' ? full : result);
  let stopConflicts = $derived(stopCheck?.stop_conflicts ?? []);
  let problems = $derived(findings.filter(({ severity }) => severity !== 'info').length);
  let preview = $derived(describePreview(result?.preview?.sure));
  let possible = $derived(describePreview(result?.preview?.possible));
  let thresholds = $derived(describeThresholds(result?.thresholds));

  const tone = {
    error: 'text-stat-danger',
    warning: 'text-stat-ratio',
    info: 'text-muted-foreground',
  };
  const label = { error: t('Error'), warning: t('Warning'), info: t('Good to know') };
  // Each rule once, in the order it acts
  const linesOf = finding =>
    [...new Set([...finding.rules, ...finding.steps])].sort((a, b) => a - b);
</script>

{#snippet actions(list)}
  {#each list as item, index (item.action)}
    <span
      class={cn('mr-1', item.action === 'delete' && 'font-medium text-stat-danger')}
      title={item.names.join('\n') + (item.count > item.names.length ? '\n…' : '')}
    >
      {item.text}{index < list.length - 1 ? ',' : '.'}
    </span>
  {/each}
{/snippet}

{#snippet details(finding)}
  {@const text = describeFinding(finding)}
  {@const path = describePath(finding)}
  <details class="group px-3 py-2 text-xs">
    <summary class="flex cursor-pointer list-none items-start gap-2">
      <ChevronRight
        size={12}
        class="mt-0.5 flex-shrink-0 text-muted-foreground transition-transform group-open:rotate-90"
      />
      {#if finding.severity === 'info'}
        <Info size={14} class="flex-shrink-0 text-muted-foreground" />
      {:else}
        <TriangleAlert size={14} class={cn('flex-shrink-0', tone[finding.severity])} />
      {/if}
      <span class="flex-1 text-foreground">{text.title}</span>
      <span class={cn('whitespace-nowrap', tone[finding.severity])}>
        {label[finding.severity]}
      </span>
    </summary>
    <div class="mt-1.5 space-y-1.5 pl-5">
      <p class="text-muted-foreground">{text.help}</p>
      <ul class="space-y-0.5 overflow-x-auto rounded-md bg-muted/40 px-2 py-1.5 font-mono">
        {#each linesOf(finding) as number (number)}
          <li class="whitespace-nowrap">
            <span class="text-muted-foreground">{number}.</span>
            {ruleText.get(number)}
          </li>
        {/each}
        {#if finding.values.line}
          <li class="whitespace-nowrap">{finding.values.line}</li>
        {/if}
      </ul>
      {#if path.length > 0}
        <div>
          <p class="text-muted-foreground">
            {t('How it happens, starting from a torrent without any tag:')}
          </p>
          <ol class="ml-4 list-decimal space-y-0.5">
            {#each path as moment, step (step)}
              <li>
                {#each moment.seen as part (part)}
                  <code class="mr-1 inline-block rounded-sm bg-muted/40 px-1">{part}</code>
                {/each}
                {t('→ rules {rules} act, tags: {tags}', {
                  rules: moment.rules,
                  tags: moment.tags,
                })}
              </li>
            {/each}
          </ol>
        </div>
      {/if}
      {#if finding.example.length > 0}
        <p>
          <span class="text-muted-foreground">{t('Example of torrent:')}</span>
          {#each describeExample(finding.example) as part (part)}
            <code class="mr-1 inline-block rounded-sm bg-muted/40 px-1">{part}</code>
          {/each}
        </p>
      {/if}
      {#if finding.steps.length > 1}
        <p>
          <span class="text-muted-foreground">{t('Rules applied, in order:')}</span>
          {finding.steps.join(' → ')}
        </p>
      {/if}
      {#if finding.fixes?.length > 0}
        <div>
          <p class="text-muted-foreground">
            {t('To solve it, choose which rule gives way (each change was checked):')}
          </p>
          <ul class="space-y-1">
            {#each finding.fixes as fix (fix.rule)}
              <li>
                {t('Rule {rule} gives way. Replace it with:', { rule: fix.rule })}
                <code
                  class="mt-0.5 block overflow-x-auto whitespace-nowrap rounded-md bg-muted/40 px-2 py-1 select-all"
                >
                  {fix.text}
                </code>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
      {#if finding.values.torrents?.length > 0}
        <div class="border-t border-border pt-1.5">
          <p class="mb-1 text-muted-foreground">
            {t('Torrents concerned ({count}):', { count: finding.values.count })}
          </p>
          <ul class="max-h-60 divide-y divide-border overflow-y-auto border border-border">
            {#each finding.values.torrents as torrent (torrent.id)}
              <li>
                <button
                  type="button"
                  class="group/link flex w-full cursor-pointer items-center gap-2 px-2 py-1 text-left text-foreground hover:bg-muted"
                  title={t('Open this torrent')}
                  onclick={() => openTorrent(torrent)}
                >
                  <span
                    class="min-w-0 flex-1 break-all underline underline-offset-2 group-hover/link:text-primary"
                  >
                    {torrent.name || torrent.id}
                  </span>
                  <ChevronRight size={12} class="flex-shrink-0 text-muted-foreground" />
                </button>
              </li>
            {/each}
          </ul>
          {#if finding.values.count > finding.values.torrents.length}
            <p class="mt-1 text-[0.6875rem] text-muted-foreground">
              {t('Only the first {count} are listed.', { count: finding.values.torrents.length })}
            </p>
          {/if}
        </div>
      {/if}
    </div>
  </details>
{/snippet}

{#if !absent && (result || error)}
  <section class="border border-border bg-card">
    <div
      class="flex flex-wrap items-center justify-between gap-2 border-b border-border px-3 py-2 text-xs"
    >
      <h2
        class="flex items-center gap-2 text-[0.6875rem] font-semibold uppercase tracking-[0.16em] text-muted-foreground"
      >
        {t('Daemon rules')}
        <span class="rounded-sm border border-border px-1.5 text-[0.625rem] normal-case">
          {t('Prototype')}
        </span>
      </h2>
      <Button variant="outline" size="sm" onclick={load} disabled={loading}>
        <RefreshCw size={12} class={cn(loading && 'animate-spin')} />
        {t('Check again')}
      </Button>
    </div>

    {#if error}
      <p class="px-3 py-2 text-xs text-stat-danger">{error}</p>
    {/if}

    {#if result}
      <div class="space-y-1 border-b border-border px-3 py-2 text-xs">
        <p class={cn('flex items-center gap-1.5', problems === 0 && 'text-stat-upload')}>
          {#if problems === 0}
            <CircleCheck size={14} />
            {t('No conflict found in {count} rules.', { count: result.report.rules.length })}
          {:else}
            <TriangleAlert size={14} class="text-stat-ratio" />
            {t('{problems} problem(s) found in {count} rules.', {
              problems,
              count: result.report.rules.length,
            })}
          {/if}
        </p>
        <p class="text-[0.6875rem] text-muted-foreground">
          {result.report.complete
            ? t(
                'Every mix of state, peers, ratio, settings and tags that your rules look at was tried ({count}), including tags added or removed by hand. No torrent is changed.',
                {
                  count: result.report.situations.toLocaleString(),
                }
              )
            : t(
                'Too many combinations to try them all: {count} were tried, some conflicts may be missing. No torrent is changed.',
                { count: result.report.situations.toLocaleString() }
              )}
        </p>
        {#if result.stale_defaults.length > 0}
          <p class="text-stat-ratio">
            {t(
              'The default settings used by the rules have changed ({keys}): restart the daemon to apply them.',
              { keys: result.stale_defaults.join(', ') }
            )}
          </p>
        {/if}
        <p>
          <span class="text-muted-foreground">
            {result.running && !result.dry_run
              ? t('At the next cycle, the rules would:')
              : t('The daemon is not acting now. If it were, the rules would:')}
          </span>
          {@render actions(preview)}
          {#if preview.length === 0}
            {t('change nothing.')}
          {/if}
        </p>
        {#if possible.length > 0}
          <p>
            <span class="text-muted-foreground">
              {t('And maybe, depending on a threshold not drawn yet:')}
            </span>
            {@render actions(possible)}
          </p>
        {/if}
        {#if thresholds.length > 0}
          <div class="text-[0.6875rem] text-muted-foreground">
            <p>
              {t(
                'Random thresholds: each range is drawn once, then kept until the rule acts. Until the value goes above it, nothing happens.'
              )}
            </p>
            <ul>
              {#each thresholds as threshold (threshold.range + threshold.rules)}
                <li>
                  {t('Rule {rules}:', { rules: threshold.rules })}
                  <code>{threshold.range}</code> →
                  <span class="font-medium text-foreground">
                    {threshold.value || t('not drawn yet')}
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>

      <div class="divide-y divide-border">
        {#each findings as finding, index (index)}
          {@render details(finding)}
        {/each}
      </div>
    {/if}
  </section>

  <!-- Its own card. Not sent by an older server -->
  {#if result?.stop_conflicts}
    <section class="border border-border bg-card">
      <div
        class="flex flex-wrap items-center justify-between gap-2 border-b border-border px-3 py-2 text-xs"
      >
        <h2
          class="text-[0.6875rem] font-semibold uppercase tracking-[0.16em] text-muted-foreground"
        >
          {t('Daemon rules and stop conditions')}
        </h2>
        <Button variant="outline" size="sm" onclick={load} disabled={loading}>
          <RefreshCw size={12} class={cn(loading && 'animate-spin')} />
          {t('Check again')}
        </Button>
      </div>
      <div class="space-y-1 px-3 py-2 text-xs">
        <p
          class={cn(
            'flex items-center gap-1.5',
            stopConflicts.length === 0 && stopCheck.stop_complete !== false && 'text-stat-upload'
          )}
        >
          {#if stopConflicts.length === 0 && stopCheck.stop_complete === false}
            <Info size={14} class="flex-shrink-0 text-muted-foreground" />
            {t('No conflict found so far.')}
          {:else if stopConflicts.length === 0}
            <CircleCheck size={14} class="flex-shrink-0" />
            {t('No rule replaces the stop conditions of your torrents.')}
          {:else}
            <TriangleAlert size={14} class="flex-shrink-0 text-stat-ratio" />
            {t('The rules can replace the stop conditions of your torrents in {count} way(s).', {
              count: stopConflicts.length,
            })}
          {/if}
        </p>
        <p class="text-[0.6875rem] text-muted-foreground">
          {stopCheck.stop_complete === false
            ? t(
                'Too many situations to try them all: some conflicts may be missing. Nothing is changed.'
              )
            : t(
                'Your rules were tried on each torrent with its own limits, in every situation they look at (peers, rates, times, tags), before its limits then once they are reached. Nothing is changed.'
              )}
        </p>
        {#if full?.state === 'done'}
          <p class="text-[0.6875rem] text-muted-foreground">
            {t('Result of the full check, which took {time}.', {
              time: duration(full.seconds),
            })}
            {#if !full.stop_complete}
              {t('It reached its longest duration before the end.')}
            {/if}
          </p>
        {:else if full?.state === 'running'}
          <div class="flex flex-wrap items-center gap-2 pt-1" role="status">
            <RefreshCw size={12} class="flex-shrink-0 animate-spin" />
            <span class="flex-1">
              {t('Full check running: {done} of {total} group(s) of torrents, for {time}.', {
                done: full.done,
                total: full.total,
                time: duration(full.seconds),
              })}
              <span class="text-muted-foreground">{t('You can leave this page.')}</span>
            </span>
            <Button variant="outline" size="sm" onclick={stopFull}>{t('Stop the check')}</Button>
          </div>
        {:else if result.stop_complete === false && result.full_check}
          <div class="flex flex-wrap items-center gap-2 pt-1">
            <span class="min-w-48 flex-1 text-stat-ratio">
              {t(
                'A full check can take from a few seconds to 30 minutes, and keeps one processor core busy. The torrents and the daemon go on as usual.'
              )}
            </span>
            <Button variant="outline" size="sm" onclick={startFull} disabled={starting}>
              {t('Run a full check')}
            </Button>
          </div>
        {/if}
        {#if full?.state === 'failed'}
          <p class="text-stat-danger" role="alert">{t('The full check was interrupted.')}</p>
        {/if}
        {#if fullError}
          <p class="text-stat-danger" role="alert">{fullError}</p>
        {/if}
        {#if openError}
          <p class="text-stat-danger" role="alert">{openError}</p>
        {/if}
      </div>
      {#if stopConflicts.length > 0}
        <div class="divide-y divide-border border-t border-border">
          {#each stopConflicts as finding, index (index)}
            {@render details(finding)}
          {/each}
        </div>
      {/if}
    </section>
  {/if}
{/if}
