<script>
  // Value of a field, asked the way the field needs it: yes / no, a list, a number with its unit…
  // `onvalue(text)` gives the value as the rules write it. It keeps what is being typed: draw it
  // again with a {#key} when the field changes or after an undo.
  import { untrack } from 'svelte';
  import Dropdown from '$lib/components/ui/Dropdown.svelte';
  import { withCurrent } from '$lib/daemon/rules.js';
  import {
    UNITS,
    bestUnit,
    choicesOf,
    isDefault,
    quote,
    typeOf,
    unquote,
    words,
  } from '$lib/daemon/plain.js';
  import { field as input } from '$lib/daemon/ui.js';

  // `byDefault`: default_config.* this value can follow ('' when it cannot)
  let { field, value, onvalue, remember, enterField, byDefault = '', label } = $props();
  const type = untrack(() => typeOf(field));
  const units = UNITS[type];
  const start = untrack(() => unquote(value));
  const first = units && bestUnit(type, start);
  let unit = $state(first?.[0] ?? '');
  let draft = $state(
    isDefault(start)
      ? ''
      : units && start && Number.isFinite(Number(start))
        ? String(Math.round((Number(start) / first[1]) * 1000) / 1000)
        : start
  );
  let follows = $derived(isDefault(value));
  const suffix = words.units[type] ?? '';

  function send() {
    const text = draft.trim();
    if (type === 'text' || type === 'tag') return onvalue(quote(text));
    const number = text.replace(',', '.');
    if (!number || !Number.isFinite(Number(number))) return onvalue('');
    const factor = units?.find(([name]) => name === unit)[1];
    onvalue(factor ? String(Math.round(Number(number) * factor)) : number);
  }
</script>

{#if type === 'bool'}
  <div class="wf-seg" role="group" aria-label={label}>
    {#each [true, false] as answer (answer)}
      <button
        type="button"
        aria-pressed={unquote(value).toLowerCase() === String(answer)}
        onclick={() => {
          remember();
          onvalue(String(answer));
        }}
      >
        {answer ? words.yes : words.no}
      </button>
    {/each}
  </div>
{:else if type === 'enum'}
  <Dropdown
    class="{input} w-full"
    aria-label={label}
    value={choicesOf(field).find(c => c.toLowerCase() === unquote(value).toLowerCase()) ??
      unquote(value)}
    onchange={e => {
      remember();
      onvalue(e.currentTarget.value);
    }}
  >
    {#each withCurrent(choicesOf(field), choicesOf(field).some(c => c.toLowerCase() === unquote(value).toLowerCase()) ? '' : unquote(value)) as choice (choice)}
      <option value={choice}>{words.values[choice] ?? choice}</option>
    {/each}
  </Dropdown>
{:else if !follows}
  <div class="flex items-center gap-1.5">
    <input
      type="text"
      inputmode={type === 'text' || type === 'tag' ? 'text' : 'decimal'}
      class="{input} min-w-0 flex-1"
      aria-label={label}
      bind:value={draft}
      onfocus={enterField}
      oninput={send}
    />
    {#if units}
      <Dropdown
        class={input}
        aria-label={label}
        value={unit}
        onchange={e => {
          remember();
          unit = e.currentTarget.value;
          send();
        }}
      >
        {#each units as [name] (name)}<option value={name}>{words.units[name]}</option>{/each}
      </Dropdown>
    {:else if suffix}
      <span class="text-xs text-muted-foreground">{suffix}</span>
    {/if}
  </div>
{/if}
{#if byDefault}
  <label class="mt-1 flex items-start gap-1.5 text-xs text-muted-foreground">
    <input
      type="checkbox"
      class="mt-0.5"
      checked={follows}
      onchange={e => {
        remember();
        if (e.currentTarget.checked) onvalue(byDefault);
        else send();
      }}
    />
    {words.use_default}
  </label>
{/if}
