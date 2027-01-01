<script>
  // One block of the workflow view of the daemon rules (see lib/daemon/workflow.js).
  import { getContext } from 'svelte';
  import { Handle, Position } from '@xyflow/svelte';
  import { t } from '$lib/daemon/i18n.svelte.js';
  import { actionLabel, fill, sayAction, sayAtom, words } from '$lib/daemon/plain.js';
  import { assignmentOf, formatAtom } from '$lib/daemon/workflow.js';
  import PlainText from './PlainText.svelte';
  import { blockIcon, toneClass } from './workflowIcons.js';

  let { id, data, selected } = $props();
  const workflow = getContext('daemonWorkflow');

  let Icon = $derived(blockIcon(data));
  let issue = $derived(workflow.issue(id));
  let order = $derived(workflow.order(id));
  let group = $derived(data.kind === 'and' || data.kind === 'or');
  let lines = $derived(data.kind === 'action' ? sayAction(data, workflow.watcher) : []);
  let first = $derived(workflow.first(id));
  let title = $derived.by(() => {
    if (data.kind === 'start') return workflow.watcher ? words.start_log : words.start;
    if (data.kind === 'cond') return first ? words.if : words.and_if;
    if (data.kind === 'and') return first ? words.if_all : words.and_if_all;
    if (data.kind === 'or') return first ? words.if_any : words.and_if_any;
    return data.kind === 'expr' ? words.free : actionLabel(data.action);
  });
  // On hover: the text as the rules file has it
  let full = $derived.by(() => {
    if (data.kind === 'cond') return formatAtom(data.atom);
    if (group) return data.items.map(formatAtom).join(`\n${data.kind === 'and' ? 'AND' : 'OR'} `);
    return data.kind === 'expr'
      ? data.text
      : data.kind === 'action'
        ? `${data.action} ${workflow.watcher ? data.tags : assignmentOf(data)}`.trim()
        : '';
  });
</script>

<div
  class="wf-block wf-plain wf-{data.kind} {toneClass(data)}"
  class:wf-selected={selected}
  class:wf-issue={!!issue}
  title={(issue ? t(issue) : full) || undefined}
>
  {#if data.kind !== 'start'}
    <Handle type="target" position={Position.Left} class="wf-handle" />
  {/if}

  <div class="wf-head">
    <span class="wf-chip"><Icon size={13} aria-hidden="true" /></span>
    <strong class="truncate">{title}</strong>
    {#if order}
      <span class="wf-badge ml-auto">{fill(words.number, { n: order })}</span>
    {/if}
  </div>

  {#if data.kind === 'start'}
    <div class="wf-body">{workflow.watcher ? words.start_log_body : words.start_body}</div>
  {:else if data.kind === 'cond'}
    <div class="wf-body"><PlainText parts={sayAtom(data.atom)} /></div>
  {:else if group}
    <ul class="wf-body wf-list">
      {#each data.items as atom, i (i)}
        <li><PlainText parts={sayAtom(atom)} /></li>
      {/each}
    </ul>
  {:else if data.kind === 'expr'}
    <div class="wf-body"><div class="line-clamp-3 break-words">{data.text || '…'}</div></div>
  {:else if lines.length}
    <div class="wf-body">
      {#each lines as line, i (i)}<div><PlainText parts={line} /></div>{/each}
    </div>
  {/if}

  {#if data.kind !== 'action'}
    <Handle type="source" position={Position.Right} class="wf-handle" />
  {/if}
</div>
