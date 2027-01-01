<script>
  // Workflow view of the daemon rules: blocks on a canvas, see lib/daemon/workflow.js.
  // `source` is the rules text it starts from; `onchange({ text, issues })` reports the rules
  // the graph stands for after every change.
  import { setContext, untrack } from 'svelte';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { SvelteFlow, Background, Controls, MiniMap, useSvelteFlow } from '@xyflow/svelte';
  import {
    Copy,
    LayoutGrid,
    Maximize2,
    Minimize2,
    Plus,
    Redo2,
    Trash2,
    TriangleAlert,
    Undo2,
    X,
    CircleCheck,
  } from '@lucide/svelte';
  import { t } from '$lib/daemon/i18n.svelte.js';
  import { ACTIONS, CONFIG_KEYS, FIELDS, isSimpleAction, withCurrent } from '$lib/daemon/rules.js';
  import {
    START_ID,
    canConnect,
    connect,
    createAction,
    createAtom,
    graphToRules,
    impact,
    insertOnLink,
    layout as layoutGraph,
    nextId,
    rulesToGraph,
  } from '$lib/daemon/workflow.js';
  import { WATCH_DIALECT, createWatchAction, createWatchAtom } from '$lib/daemon/watchWorkflow.js';
  import { WATCH_ACTIONS, WATCH_FIELDS } from '$lib/daemon/watchRules.js';
  import {
    COMMON_FIELDS,
    COMMON_LOG_FIELDS,
    COMMON_SETTINGS,
    TEMPLATES,
    WATCH_TEMPLATES,
    actionLabel,
    choicesOf,
    heightOf,
    sayRule,
    typeOf,
    words,
  } from '$lib/daemon/plain.js';
  import { btn, btnPrimary, field } from '$lib/daemon/ui.js';
  import AtomEditor from './AtomEditor.svelte';
  import FieldPicker from './FieldPicker.svelte';
  import PlainText from './PlainText.svelte';
  import ValueInput from './ValueInput.svelte';
  import WatchActionPanel from './WatchActionPanel.svelte';
  import WorkflowBlock from './WorkflowBlock.svelte';
  import WorkflowEdge from './WorkflowEdge.svelte';
  import { blockIcon, toneClass } from './workflowIcons.js';

  // `profile`: 'daemon' (rules.txt) or 'watcher' (watcher_rules.txt)
  let { source, onchange, profile = 'daemon' } = $props();
  const watcher = untrack(() => profile === 'watcher');
  const dialect = watcher ? WATCH_DIALECT : undefined;
  const fields = watcher ? WATCH_FIELDS : FIELDS;
  const common = watcher ? COMMON_LOG_FIELDS : COMMON_FIELDS;
  const templates = watcher ? WATCH_TEMPLATES : TEMPLATES;
  const COLUMN = 385;
  const GAP = 44;
  // The rules are not lined up: each one starts more or less to the right, its action a bit lower
  const STAGGER = [
    { x: 0, y: 34 },
    { x: 95, y: 18 },
    { x: 30, y: 44 },
    { x: 125, y: 26 },
  ];
  const shiftFrom = first => (rule, depth) => {
    const { x, y } = STAGGER[(rule + first) % STAGGER.length];
    // The start block is narrower than the others
    return { x: x - 50, y: y * (depth - 1) };
  };
  const heights = data => heightOf(data, watcher) + GAP;
  const layout = (n, e, first = 0) =>
    layoutGraph(n, e, false, { column: COLUMN, heightOf: heights, shift: shiftFrom(first) });
  const actions = watcher ? WATCH_ACTIONS : ACTIONS;
  const newAction = watcher ? createWatchAction : createAction;
  const newAtom = watcher ? createWatchAtom : () => createAtom();

  const { screenToFlowPosition, fitView } = useSvelteFlow();
  const initial = untrack(() => {
    const graph = rulesToGraph(source, dialect);
    return { ...graph, ...layout(graph.nodes, graph.edges) };
  });
  const firstBlocks = initial.nodes.filter(n => n.position.y < 520).map(n => ({ id: n.id }));
  const nodeTypes = { block: WorkflowBlock };
  const edgeTypes = { rule: WorkflowEdge };

  let nodes = $state.raw(initial.nodes);
  let edges = $state.raw(initial.edges);
  let past = $state.raw([]);
  let future = $state.raw([]);
  let fullscreen = $state(false);
  let hoverLink = $state('');
  let notice = $state('');
  let choosing = $state(false); // list of ready-made rules
  let epoch = $state(0); // after an undo, the fields of the panel are drawn again

  let result = $derived(graphToRules(nodes, edges, dialect));
  let issueById = $derived(new Map(result.issues.map(issue => [issue.id, issue.key])));
  let selectedNodes = $derived(nodes.filter(n => n.selected));
  let selectedEdges = $derived(edges.filter(e => e.selected));
  let current = $derived(
    selectedNodes.length === 1 && !selectedEdges.length ? selectedNodes[0] : null
  );
  let risks = $derived(watcher ? {} : impact(nodes));
  let ruleCount = $derived(Object.keys(result.order).length);

  // Blocks from the start to the selected one: their links stand out
  let path = $derived.by(() => {
    const parents = new Map(edges.map(e => [e.target, e.source]));
    const ids = new Set();
    for (let id = current?.id; id && !ids.has(id); id = parents.get(id)) ids.add(id);
    return ids;
  });
  let actionTones = $derived(
    new Map(nodes.filter(n => n.data.kind === 'action').map(n => [n.id, toneClass(n.data)]))
  );

  // The rule of the selected block, as a sentence (when it belongs to only one)
  let sentence = $derived.by(() => {
    if (!current || current.data.kind === 'start') return null;
    const byId = new Map(nodes.map(n => [n.id, n]));
    let id = current.id;
    while (byId.get(id)?.data.kind !== 'action') {
      const next = edges.filter(e => e.source === id);
      if (next.length !== 1) return null;
      id = next[0].target;
    }
    const action = byId.get(id).data;
    const blocks = [];
    for (let e = edges.find(x => x.target === id); e;) {
      const { source: from } = e;
      if (from !== START_ID) blocks.unshift(byId.get(from).data);
      e = edges.find(x => x.target === from);
    }
    return blocks.length ? sayRule(blocks, action, watcher) : null;
  });

  setContext('daemonWorkflow', {
    edgeTone: target => actionTones.get(target) ?? '',
    onPath: target => path.has(target),
    issue: id => issueById.get(id),
    order: id => result.order[id],
    watcher,
    first: id => edges.some(e => e.target === id && e.source === START_ID),
  });

  $effect(() => {
    onchange?.({ text: result.text, issues: result.issues });
  });

  const PALETTE = [
    { group: 'add_cond', kind: 'cond', label: words.p_cond },
    { group: 'add_cond', kind: 'and', label: words.p_and },
    { group: 'add_cond', kind: 'or', label: words.p_or },
    ...actions.map(action => ({
      group: 'add_act',
      kind: 'action',
      action,
      label: actionLabel(action),
    })),
    { group: 'advanced', kind: 'expr', label: words.p_expr },
  ];

  function dataFor(item) {
    if (item.kind === 'cond') return { kind: 'cond', atom: newAtom() };
    if (item.kind === 'and' || item.kind === 'or') {
      return {
        kind: item.kind,
        items: watcher
          ? [newAtom(), createAtom('log.level', '~', 'WARN')]
          : [createAtom('stats.ratio', '>=', '2'), createAtom('stats.leechers', '>', '0')],
      };
    }
    if (item.kind === 'expr') return { kind: 'expr', text: '' };
    const data = newAction(item.action);
    // Nothing made up: what is missing is asked for
    if (/tags$/.test(item.action)) data[watcher ? 'tags' : 'text'] = '';
    return data;
  }

  // ---- History -------------------------------------------------------------------------

  // A text field was entered: a step of the history only once something is typed
  let entered = false;
  function enterField() {
    entered = true;
  }

  function remember() {
    entered = false;
    past = [...past.slice(-49), { nodes, edges }];
    future = [];
    notice = '';
  }

  function restore(undo) {
    const stack = undo ? past : future;
    const saved = stack.at(-1);
    if (!saved) return;
    const now = { nodes, edges };
    past = undo ? past.slice(0, -1) : [...past, now];
    future = undo ? [...future, now] : future.slice(0, -1);
    ({ nodes, edges } = saved);
    epoch++;
  }

  // ---- Blocks --------------------------------------------------------------------------

  function freePosition(point) {
    // A block is 300px wide
    const taken = p =>
      nodes.some(n => Math.abs(n.position.x - p.x) < 300 && Math.abs(n.position.y - p.y) < 130);
    while (taken(point)) point = { ...point, y: point.y + 140 };
    return point;
  }

  function selectOnly(id) {
    nodes = nodes.map(n => ({ ...n, selected: n.id === id }));
    if (edges.some(e => e.selected)) edges = edges.map(e => ({ ...e, selected: false }));
  }

  function add(item, position = null, link = null) {
    const data = dataFor(item);
    if (link && data.kind === 'action') {
      notice = 'wf_err_dead_end';
      return;
    }
    remember();
    const id = nextId();
    let point;
    if (link) {
      const from = nodes.find(n => n.id === link.source).position;
      const to = nodes.find(n => n.id === link.target).position;
      point = freePosition({ x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 + 70 });
      edges = insertOnLink(edges, link, id);
    } else if (position) {
      point = position; // dropped: exactly where the user let go
    } else {
      // After the selected block (or the start), below its other children
      const parent =
        current && current.data.kind !== 'action' ? current : nodes.find(n => n.id === START_ID);
      const siblings = edges
        .filter(e => e.source === parent.id)
        .map(e => nodes.find(n => n.id === e.target)?.position.y ?? parent.position.y);
      point = freePosition({
        x: parent.position.x + COLUMN,
        y: siblings.length ? Math.max(...siblings) + 140 : parent.position.y,
      });
      edges = connect(edges, parent.id, id);
    }
    nodes = [...nodes, { id, type: 'block', position: point, data, deletable: true }];
    selectOnly(id);
  }

  /** Adds a whole rule at the end, ready to adjust: its first condition is selected. */
  function addRule(line) {
    choosing = false;
    remember();
    const graph = rulesToGraph(line, dialect);
    const rules = edges.filter(e => e.source === START_ID).length;
    const added = layout(graph.nodes, graph.edges, rules).nodes.filter(n => n.id !== START_ID);
    const placed = nodes.filter(n => n.id !== START_ID);
    const bottom = Math.max(0, ...placed.map(n => n.position.y + heights(n.data)));
    nodes = [
      ...nodes,
      ...added.map(n => ({ ...n, position: { x: n.position.x, y: bottom + n.position.y } })),
    ];
    edges = [...edges, ...graph.edges];
    selectOnly(added[0].id);
    setTimeout(() => {
      fitView({ nodes: added.map(n => ({ id: n.id })), maxZoom: 1, padding: '15%', duration: 300 });
    }, 60);
  }

  function duplicate() {
    if (!current || current.data.kind === 'start') return;
    remember();
    const id = nextId();
    const copy = structuredClone($state.snapshot(current.data));
    const point = freePosition({ x: current.position.x, y: current.position.y + 140 });
    nodes = [...nodes, { id, type: 'block', position: point, data: copy, deletable: true }];
    const parent = edges.find(e => e.target === current.id)?.source;
    if (parent) edges = connect(edges, parent, id);
    selectOnly(id);
  }

  function removeSelected() {
    const ids = new Set(selectedNodes.filter(n => n.id !== START_ID).map(n => n.id));
    const links = new Set(selectedEdges.map(e => e.id));
    if (!ids.size && !links.size) return;
    remember();
    nodes = nodes.filter(n => !ids.has(n.id));
    edges = edges.filter(e => !links.has(e.id) && !ids.has(e.source) && !ids.has(e.target));
  }

  function edit(changes) {
    if (entered) remember();
    const id = current?.id;
    nodes = nodes.map(n => (n.id === id ? { ...n, data: { ...n.data, ...changes } } : n));
  }

  /** Edits one comparison; it is then written from its fields, no longer from its old text. */
  function editAtom(index, changes) {
    const data = current.data;
    if (data.kind === 'cond') {
      edit({ atom: { ...data.atom, ...changes, raw: undefined } });
    } else {
      edit({
        items: data.items.map((atom, i) =>
          i === index ? { ...atom, ...changes, raw: undefined } : atom
        ),
      });
    }
  }

  /** One more comparison; a single condition becomes a group. */
  function addItem() {
    remember();
    const { data } = current;
    const atom = createAtom(watcher ? 'log.message' : 'tags', watcher ? '~' : '=', '');
    if (data.kind === 'cond') edit({ kind: 'and', items: [data.atom, atom], atom: undefined });
    else edit({ items: [...data.items, atom] });
  }

  function tidy() {
    remember();
    ({ nodes, edges } = layout(nodes, edges));
    fitView({ padding: '5%', duration: 200 });
  }

  function focusIssue(issue) {
    selectOnly(issue.id);
    const target = nodes.find(n => n.id === issue.id);
    if (target) fitView({ nodes: [target], maxZoom: 1.1, duration: 200 });
  }

  // ---- Delete targets ------------------------------------------------------------------

  const DELETE_TARGETS = ['instance', 'watchfile', 'archive'];
  function deleteTargets(text) {
    return DELETE_TARGETS.filter(target => (text ?? '').includes(target));
  }
  function toggleDeleteTarget(target, on) {
    remember();
    const chosen = new Set(deleteTargets(current.data.text));
    if (on) chosen.add(target);
    else chosen.delete(target);
    edit({ text: DELETE_TARGETS.filter(x => chosen.has(x)).join(',') });
  }

  // ---- Canvas events -------------------------------------------------------------------

  function linkAt(event) {
    return (
      document
        .elementsFromPoint(event.clientX, event.clientY)
        .find(el => el.matches('.dm-wf .svelte-flow__edge-interaction'))
        ?.closest('[data-id]')?.dataset.id ?? ''
    );
  }

  /** Highlights the link a dragged block would be inserted into. */
  function setHover(id) {
    if (id === hoverLink) return;
    hoverLink = id;
    edges = edges.map(e => {
      const hovered = e.id === id;
      return hovered === (e.class === 'wf-hover') ? e : { ...e, class: hovered ? 'wf-hover' : '' };
    });
  }

  function drop(event) {
    event.preventDefault();
    setHover('');
    const index = event.dataTransfer.getData('application/x-rustatio-block');
    const item = PALETTE[Number(index)];
    if (!index || !item) return;
    const link = edges.find(e => e.id === linkAt(event));
    add(item, screenToFlowPosition({ x: event.clientX, y: event.clientY }), link ?? null);
  }

  function beforeConnect(connection) {
    if (canConnect(nodes, edges, connection.source, connection.target)) {
      remember();
      edges = connect(edges, connection.source, connection.target);
    }
    return null;
  }

  async function beforeDelete({ nodes: doomed }) {
    if (doomed.some(n => n.id === START_ID)) return false;
    remember();
    return true;
  }

  function keydown(event) {
    if (event.defaultPrevented) return;
    if (event.key === 'Escape' && choosing) {
      choosing = false;
      return;
    }
    if (event.key === 'Escape' && fullscreen) {
      fullscreen = false;
      return;
    }
    if (event.target.closest?.('input,textarea,select,[contenteditable]')) return;
    if (!event.target.closest?.('.dm-wf')) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      restore(!event.shiftKey);
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'y') {
      event.preventDefault();
      restore(false);
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="dm-wf flex flex-col border border-border bg-background" class:dm-wf-full={fullscreen}>
  <!-- Toolbar -->
  <div class="flex flex-wrap items-center gap-1.5 border-b border-border p-1.5">
    <button
      type="button"
      class={btnPrimary}
      aria-expanded={choosing}
      onclick={() => (choosing = !choosing)}
    >
      <Plus size={12} />{words.new_rule}
    </button>
    <button
      type="button"
      class={btn}
      disabled={!past.length}
      onclick={() => restore(true)}
      title={t('wf_undo')}
      aria-label={t('wf_undo')}
    >
      <Undo2 size={12} />
    </button>
    <button
      type="button"
      class={btn}
      disabled={!future.length}
      onclick={() => restore(false)}
      title={t('wf_redo')}
      aria-label={t('wf_redo')}
    >
      <Redo2 size={12} />
    </button>
    <button type="button" class={btn} onclick={tidy}>
      <LayoutGrid size={12} />
      {t('wf_tidy')}
    </button>
    <button type="button" class="{btn} ml-auto" onclick={() => (fullscreen = !fullscreen)}>
      {#if fullscreen}<Minimize2 size={12} />{t('wf_exit_fullscreen')}{:else}<Maximize2
          size={12}
        />{t('wf_fullscreen')}{/if}
    </button>
  </div>

  <div class="dm-wf-main">
    <!-- Palette -->
    <aside class="dm-wf-side border-r border-border" aria-label={words.add_cond}>
      {#snippet tool(item, index)}
        {@const Icon = blockIcon(item)}
        <button
          type="button"
          draggable="true"
          class="dm-wf-tool {toneClass(item)}"
          title={words.action_hints[item.action]}
          ondragstart={event =>
            event.dataTransfer.setData('application/x-rustatio-block', String(index))}
          ondragend={() => setHover('')}
          onclick={() => add(item)}
        >
          <span class="wf-chip"><Icon size={13} aria-hidden="true" /></span>
          <span class="min-w-0">{item.label}</span>
        </button>
      {/snippet}
      {#each ['add_cond', 'add_act'] as group (group)}
        <div class="wf-side-title">{words[group]}</div>
        {#each PALETTE as item, index (index)}
          {#if item.group === group}{@render tool(item, index)}{/if}
        {/each}
      {/each}
      <details class="wf-more-box">
        <summary>{words.advanced}</summary>
        {#each PALETTE as item, index (index)}
          {#if item.group === 'advanced'}{@render tool(item, index)}{/if}
        {/each}
      </details>
    </aside>

    <!-- Canvas -->
    <section
      class="dm-wf-canvas"
      aria-label="Workflow"
      ondragover={event => {
        event.preventDefault();
        setHover(linkAt(event));
      }}
      ondragleave={() => setHover('')}
      ondrop={drop}
    >
      <SvelteFlow
        bind:nodes
        bind:edges
        {nodeTypes}
        {edgeTypes}
        fitView
        fitViewOptions={{ padding: '4%', maxZoom: 1, nodes: firstBlocks }}
        minZoom={0.15}
        deleteKey={['Delete', 'Backspace']}
        isValidConnection={c => canConnect(nodes, edges, c.source, c.target)}
        onbeforeconnect={beforeConnect}
        onbeforedelete={beforeDelete}
        onnodedragstart={remember}
        defaultEdgeOptions={{ type: 'rule' }}
      >
        <Background gap={20} />
        <Controls showLock={false} />
        <MiniMap
          width={140}
          height={90}
          nodeClass={n => toneClass(n.data)}
          nodeBorderRadius={20}
          pannable
          zoomable
        />
      </SvelteFlow>
      {#if choosing}
        <div class="wf-templates">
          <div class="mb-2 flex items-center justify-between gap-2">
            <strong>{words.new_rule_title}</strong>
            <button
              type="button"
              class="cursor-pointer p-1"
              aria-label={words.close}
              onclick={() => (choosing = false)}
            >
              <X size={14} />
            </button>
          </div>
          <div class="wf-template-grid">
            {#each templates as template (template.key)}
              {@const Icon = blockIcon({ kind: 'action', action: template.action })}
              {@const [title, hint] = words.templates[template.key]}
              <button
                type="button"
                class="wf-template dm-act-{template.action}"
                onclick={() => addRule(template.line)}
              >
                <span class="wf-chip"><Icon size={13} aria-hidden="true" /></span>
                <span><b>{title}</b><small>{hint}</small></span>
              </button>
            {/each}
            <button
              type="button"
              class="wf-template wf-tone-expr"
              onclick={() =>
                addRule(
                  watcher
                    ? 'log.message ~ error | pause | | strikes=3 window=1h duration=1h'
                    : 'stats.leechers = 0 | pause |'
                )}
            >
              <span class="wf-chip"><Plus size={13} aria-hidden="true" /></span>
              <span><b>{words.new_rule_blank}</b><small>{words.new_rule_blank_hint}</small></span>
            </button>
          </div>
        </div>
      {/if}
    </section>

    <!-- Properties -->
    <aside class="dm-wf-side border-l border-border" aria-label={words.panel}>
      <div class="wf-side-title">{words.panel}</div>
      {#if selectedNodes.length + selectedEdges.length > 1}
        <p class="mb-2 text-xs">
          {t('wf_selected', { n: selectedNodes.length + selectedEdges.length })}
        </p>
        <button type="button" class="{btn} w-full" onclick={removeSelected}>
          <Trash2 size={12} />{t('wf_remove')}
        </button>
      {:else if selectedEdges.length === 1 && !selectedNodes.length}
        <button type="button" class="{btn} w-full" onclick={removeSelected}>
          <Trash2 size={12} />{t('wf_remove')}
        </button>
      {:else if !current}
        <p class="text-xs">{words.empty_title}</p>
        <ul class="mt-2 list-disc space-y-1 pl-4 text-xs text-muted-foreground">
          {#each words.empty_steps as step (step)}<li>{step}</li>{/each}
        </ul>
      {:else}
        {@const data = current.data}
        {#if issueById.get(current.id)}
          <p class="mb-2 flex items-start gap-1 text-xs text-stat-danger">
            <TriangleAlert size={12} class="mt-0.5 shrink-0" />{t(issueById.get(current.id))}
          </p>
        {/if}

        {#if sentence}
          <p class="wf-sentence"><PlainText parts={sentence} /></p>
        {/if}

        {#if data.kind === 'start'}
          <p class="text-xs text-muted-foreground">
            {t(watcher ? 'wf_start_hint_log' : 'wf_start_hint')}
          </p>
        {:else if data.kind === 'cond' || data.kind === 'and' || data.kind === 'or'}
          {#if data.kind !== 'cond'}
            <div class="mb-1 text-xs">{words.all_any}</div>
            <div class="wf-seg mb-2" role="group" aria-label={words.all_any}>
              {#each ['and', 'or'] as kind (kind)}
                <button
                  type="button"
                  aria-pressed={data.kind === kind}
                  onclick={() => {
                    remember();
                    edit({ kind });
                  }}
                >
                  {kind === 'and' ? words.all : words.any}
                </button>
              {/each}
            </div>
          {/if}
          <div class="space-y-1.5">
            {#each data.kind === 'cond' ? [data.atom] : data.items as atom, index (index)}
              {#key `${current.id}/${epoch}/${data.items?.length}`}
                <AtomEditor
                  {atom}
                  {fields}
                  {common}
                  {watcher}
                  {remember}
                  {enterField}
                  onedit={changes => editAtom(index, changes)}
                  onremove={data.items?.length > 1
                    ? () => {
                        remember();
                        edit({ items: data.items.filter((_, i) => i !== index) });
                      }
                    : null}
                />
              {/key}
            {/each}
          </div>
          <button type="button" class="{btn} mt-2 w-full" onclick={addItem}>
            <Plus size={12} />{words.add_item}
          </button>
        {:else if data.kind === 'expr'}
          <p class="mb-1 text-xs text-muted-foreground">{t('wf_expr_hint')}</p>
          <textarea
            class="{field} h-auto w-full resize-y py-1 font-mono"
            rows="5"
            spellcheck="false"
            value={data.text}
            onfocus={enterField}
            oninput={e => edit({ text: e.currentTarget.value.replace(/\n/g, ' ') })}></textarea>
        {:else if data.kind === 'action'}
          <label class="mb-2 block text-xs">
            {words.act_what}
            <Dropdown
              class="{field} dm-tone dm-act-{data.action} mt-1 w-full font-semibold"
              value={data.action}
              onchange={e => {
                remember();
                const action = e.currentTarget.value;
                if (watcher) edit({ action });
                else {
                  const { conf, value, text } = dataFor({ kind: 'action', action });
                  const keep = /tags$/.test(action) && /tags$/.test(data.action);
                  edit({ action, conf, value, text: keep ? data.text : text });
                }
              }}
            >
              {#each withCurrent(actions, data.action) as action (action)}
                <option value={action}>{actionLabel(action)}</option>
              {/each}
            </Dropdown>
          </label>
          {#if words.action_hints[data.action]}
            <p class="mb-2 text-xs text-muted-foreground">{words.action_hints[data.action]}</p>
          {/if}
          {#if watcher}
            <WatchActionPanel {data} {edit} {enterField} />
          {:else if data.action === 'update'}
            <div class="mb-1 text-xs">{words.setting}</div>
            <FieldPicker
              value={data.conf}
              fields={CONFIG_KEYS}
              common={COMMON_SETTINGS}
              label={words.setting}
              onpick={conf => {
                remember();
                edit({
                  conf,
                  value: typeOf(conf) === 'bool' ? 'true' : (choicesOf(conf)[0] ?? ''),
                });
              }}
            />
            <div class="mb-1 mt-2 text-xs">{words.new_value}</div>
            {#key `${current.id}/${epoch}/${data.conf}`}
              <ValueInput
                field={data.conf}
                value={data.value}
                label={words.new_value}
                byDefault={`default_${data.conf}`}
                onvalue={value => edit({ value })}
                {remember}
                {enterField}
              />
            {/key}
          {:else if data.action === 'delete'}
            {#each DELETE_TARGETS as target (target)}
              <label class="flex items-start gap-2 py-0.5 text-xs">
                <input
                  type="checkbox"
                  class="mt-0.5"
                  checked={deleteTargets(data.text).includes(target)}
                  onchange={e => toggleDeleteTarget(target, e.currentTarget.checked)}
                />
                {words.delete_targets[target]}
              </label>
            {/each}
          {:else if !isSimpleAction(data.action)}
            <label class="block text-xs">
              {words.tags_label}
              <input
                type="text"
                class="{field} mt-1 w-full"
                value={data.text}
                onfocus={enterField}
                oninput={e => edit({ text: e.currentTarget.value })}
              />
            </label>
          {/if}
        {/if}

        {#if data.kind !== 'start'}
          <div class="mt-3 flex flex-wrap gap-1.5">
            <button type="button" class="{btn} flex-1" onclick={duplicate}>
              <Copy size={12} />{t('wf_duplicate')}
            </button>
            <button type="button" class="{btn} flex-1" onclick={removeSelected}>
              <Trash2 size={12} />{t('wf_remove')}
            </button>
          </div>
        {/if}
      {/if}
    </aside>
  </div>

  <!-- Status -->
  <div
    class="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-border px-2 py-1.5 text-xs"
  >
    {#if result.issues.length}
      <span class="flex items-center gap-1 text-stat-danger">
        <TriangleAlert size={12} />{t('wf_issues', { n: result.issues.length })}
      </span>
      <button
        type="button"
        class="text-stat-danger underline cursor-pointer"
        onclick={() => focusIssue(result.issues[0])}
      >
        {t(result.issues[0].key)}
      </button>
    {:else}
      <span class="flex items-center gap-1 text-stat-upload">
        <CircleCheck size={12} />{t('wf_ok', { n: ruleCount })}
      </span>
    {/if}
    {#if notice}<span class="text-stat-danger">{t(notice)}</span>{/if}
    {#if initial.comments}<span class="text-muted-foreground">{t('wf_warn_comments')}</span>{/if}
    {#if initial.skipped}
      <span class="text-stat-ratio">{t('wf_warn_skipped', { n: initial.skipped })}</span>
    {/if}
    {#if risks.instance}<strong class="dm-act-delete" style="color: var(--tone)">
        {t('wf_impact_instance')}
      </strong>{/if}
    {#if risks.file}<strong class="dm-act-delete" style="color: var(--tone)">
        {t('wf_impact_file')}
      </strong>{/if}
  </div>
</div>
