<script>
  // One comparison, edited in plain words. `onedit({ field, op, val })` gives what changed.
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { X } from '@lucide/svelte';
  import { CONFIG_KEYS } from '$lib/daemon/rules.js';
  import { choicesOf, parseRange, typeOf, words } from '$lib/daemon/plain.js';
  import { field as input } from '$lib/daemon/ui.js';
  import FieldPicker from './FieldPicker.svelte';
  import ValueInput from './ValueInput.svelte';

  let { atom, fields, common, watcher, onedit, onremove, remember, enterField } = $props();

  let type = $derived(typeOf(atom.field));
  let range = $derived(parseRange(atom));
  let op = $derived(range ? 'range' : atom.op === ':' ? '=' : atom.op);
  let ops = $derived.by(() => {
    if (type === 'bool') return [];
    if (type === 'tag') return ['=', '!='];
    if (type === 'enum') return watcher && atom.op === '~' ? ['~', '!='] : ['=', '!='];
    if (type === 'text') return ['~', '=', '!='];
    return ['>=', '>', '<=', '<', '=', '!=', ...(watcher ? [] : ['range'])];
  });
  let shownOps = $derived(ops.includes(op) || !ops.length ? ops : [...ops, op]);

  function opLabel(name) {
    if (type === 'tag' && name === '=') return words.tag_choice_has;
    if (type === 'tag' && name === '!=') return words.tag_choice_hasnt;
    if (type === 'enum' || type === 'text') {
      if (name === '=' || (type === 'enum' && name === '~')) return words.is;
      if (name === '!=') return words.is_not;
    }
    return words.choices[name] ?? name;
  }

  function pickField(name) {
    remember();
    const next = typeOf(name);
    if (next === type && next !== 'enum') return onedit({ field: name });
    const start = {
      bool: { op: '=', val: 'true' },
      enum: { op: name === 'log.level' ? '~' : '=', val: choicesOf(name)[0] },
      tag: { op: '=', val: '' },
      text: { op: '~', val: '' },
    }[next];
    onedit({ field: name, ...(start ?? { op: '>=', val: '' }) });
  }

  function pickOp(name) {
    remember();
    if (name === 'range') {
      const low = Number(atom.val) || 1;
      onedit({ op: ':', val: `${low} - ${low + 1}` });
    } else onedit({ op: name, val: range ? range.low : atom.val });
  }

  function setRange(changes) {
    const next = { ...range, ...changes };
    const clean = text => text.replace(',', '.').replace(/[^\d.]/g, '') || '0';
    onedit({ op: ':', val: `${clean(next.low)} - ${clean(next.high)}` });
  }
</script>

<div class="space-y-1.5 border border-border p-1.5">
  <div class="flex items-start gap-1">
    <div class="min-w-0 flex-1">
      <FieldPicker value={atom.field} {fields} {common} label={words.what} onpick={pickField} />
    </div>
    {#if onremove}
      <button
        type="button"
        class="cursor-pointer p-1.5 text-muted-foreground hover:text-stat-danger"
        aria-label={words.remove}
        title={words.remove}
        onclick={onremove}
      >
        <X size={12} />
      </button>
    {/if}
  </div>
  {#if ops.length}
    <Dropdown
      class="{input} w-full"
      aria-label={words.how}
      value={op}
      onchange={e => pickOp(e.currentTarget.value)}
    >
      {#each shownOps as name (name)}<option value={name}>{opLabel(name)}</option>{/each}
    </Dropdown>
  {/if}
  {#if range}
    <div class="flex items-center gap-1.5 text-xs">
      {#each ['low', 'high'] as end (end)}
        {#if end === 'high'}<span class="text-muted-foreground">{words.and}</span>{/if}
        <input
          type="text"
          inputmode="decimal"
          class="{input} min-w-0 flex-1"
          aria-label={words[end]}
          value={range[end]}
          onfocus={enterField}
          onchange={e => setRange({ [end]: e.currentTarget.value })}
        />
      {/each}
    </div>
  {:else}
    {#key atom.field}
      <ValueInput
        field={atom.field}
        value={type === 'bool' && atom.op === '!=' && /^(true|false)$/i.test(atom.val)
          ? String(!/^true$/i.test(atom.val))
          : atom.val}
        label={words.value}
        byDefault={!watcher && CONFIG_KEYS.includes(atom.field) && !/^(bool|text|enum)$/.test(type)
          ? `default_${atom.field}`
          : ''}
        onvalue={val => onedit(type === 'bool' ? { op: '=', val } : { val })}
        {remember}
        {enterField}
      />
    {/key}
  {/if}
</div>
