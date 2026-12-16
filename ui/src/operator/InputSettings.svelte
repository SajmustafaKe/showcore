<script lang="ts">
  import { onMount } from "svelte";
  import { inputConfig, inputSetConfig, midiLearn, midiPorts, onInputEvent, onMidiLearn, type InputEvent, type MidiBinding } from "../lib/api";
  import { t } from "../lib/i18n.svelte";

  // Outside controls: OSC from a tablet or Companion, MIDI pads and keys. Every change is saved as it is made. Both speak the same short
  // actions as the phone remote's link: next, prev, clear, undo, item:N, slide:N, obs:Scene.
  let { remote }: { remote: string } = $props();
  let oscPort = $state(0);
  let oscLan = $state(false);
  let device = $state("");
  let bindings = $state<MidiBinding[]>([]);
  let ports = $state<string[]>([]);
  let learning = $state(false);
  let last = $state<InputEvent | null>(null);
  let note = $state("");
  let error = $state("");

  // What a pad or key can do; item, slide and obs take a value ("slide:3").
  const VERBS: [string, string][] = [["next", "Next"], ["prev", "Previous"], ["clear", "Clear"], ["undo", "Undo"], ["item", "Go live with item"], ["slide", "Show slide"], ["obs", "Switch OBS scene"]];
  const takes = (verb: string) => ["item", "slide", "obs"].includes(verb);
  const verbOf = (a: string) => a.split(":")[0];
  const valueOf = (a: string) => a.slice(a.indexOf(":") + 1 || a.length);
  const choose = (b: MidiBinding, verb: string, value: string) => {
    b.action = takes(verb) ? `${verb}:${value || (verb === "obs" ? "" : "1")}` : verb;
    void save();
  };
  const link = (c: string) => remote.replace("/?t=", `/api/cmd?c=${c}&t=`);

  onMount(() => {
    inputConfig().then((c) => {
      [oscPort, oscLan, device, bindings] = [c.osc_port, c.osc_lan, c.midi_device, c.bindings];
    });
    refresh();
    const off = [
      onInputEvent((e) => (last = e)),
      onMidiLearn((k) => {
        learning = false;
        bindings.push({ ...k, action: "next" });
        void save();
      }),
    ];
    return () => {
      off.forEach((f) => f());
      midiLearn(false);
    };
  });

  const refresh = () => midiPorts().then((p) => (ports = p)).catch(() => (ports = []));
  async function save() {
    note = error = "";
    try {
      await inputSetConfig({ osc_port: oscPort || 0, osc_lan: oscLan, midi_device: device, bindings: $state.snapshot(bindings) });
      note = t("Saved.");
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }
  // The device must be open before a press can be heard, so learning saves first.
  async function learn() {
    if (learning) {
      learning = false;
      await midiLearn(false);
    } else if (await save()) {
      learning = true;
      await midiLearn(true);
    }
  }
  const name = (b: MidiBinding) => `${b.kind === "note" ? t("MIDI note") : t("Controller")} ${b.number}${b.channel ? ` · ${t("channel")} ${b.channel}` : ""}`;
</script>

<div class="card">
  <h4>{t("Link (Stream Deck, Companion, scripts)")}</h4>
  {#if remote}
    <code>POST {link("next")}</code>
    <div class="muted">{t("Replace next with prev, clear, undo, item:3, slide:2 or obs:Scene%20name. Start the phone remote first.")}</div>
  {:else}
    <div class="muted">{t("Start the phone remote to get a link.")}</div>
  {/if}

  <h4>OSC</h4>
  <div class="row">
    <input type="number" min="0" max="65535" aria-label={t("OSC port (0 is off)")} bind:value={oscPort} onchange={save} style="width: 6rem; flex: none" />
    <span class="muted">{t("Port (0 is off)")}</span>
  </div>
  <label class="check"><input type="checkbox" bind:checked={oscLan} onchange={save} /> {t("Accept from other devices on the network")}</label>
  <div class="muted">{t("Send /showcore/next, /showcore/prev, /showcore/clear, /showcore/undo, /showcore/item 3, /showcore/slide 2 or /showcore/obs \"Scene\".")}</div>

  <h4>MIDI</h4>
  <div class="row">
    <select aria-label={t("MIDI device")} bind:value={device} onchange={save}>
      <option value="">{t("Off")}</option>
      {#if device && !ports.includes(device)}<option value={device}>{device}</option>{/if}
      {#each ports as p}<option value={p}>{p}</option>{/each}
    </select>
    <button onclick={refresh}>{t("Refresh")}</button>
  </div>
  {#each bindings as b, i}
    <div class="row">
      <span class="key">{name(b)}</span>
      <select class="grow" aria-label={`${t("Action")}: ${name(b)}`} value={verbOf(b.action)} onchange={(e) => choose(b, e.currentTarget.value, "")}>
        {#if !VERBS.some(([v]) => v === verbOf(b.action))}<option value={verbOf(b.action)}>{b.action}</option>{/if}
        {#each VERBS as [v, label]}<option value={v}>{t(label)}</option>{/each}
      </select>
      {#if takes(verbOf(b.action))}
        <input
          class="value"
          type={verbOf(b.action) === "obs" ? "text" : "number"}
          min="1"
          aria-label={`${verbOf(b.action) === "obs" ? t("Scene name") : t("Number")}: ${name(b)}`}
          value={valueOf(b.action)}
          onchange={(e) => choose(b, verbOf(b.action), e.currentTarget.value.trim())}
        />
      {/if}
      <button class="x" aria-label={t("Remove")} title={t("Remove")} onclick={() => (bindings.splice(i, 1), save())}>×</button>
    </div>
  {/each}
  <button class:on={learning} aria-pressed={learning} aria-describedby={device ? undefined : "midi-hint"} disabled={!device} onclick={learn}>
    {learning ? t("Press a key or pad… (click to cancel)") : t("Add a button (then press it)")}
  </button>
  {#if !device}<div id="midi-hint" class="muted">{t("Choose a MIDI device above to add buttons.")}</div>{/if}

  {#if note}<div class="muted" role="status">{note}</div>{/if}
  {#if error}<div class="error" role="alert">{error}</div>{/if}
  {#if last}
    <div class={last.error ? "error" : "muted"} role={last.error ? "alert" : "status"}>
      {last.source}: {last.action}{last.error ? ` (${last.error})` : ""}
    </div>
  {/if}
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  h4 { margin: 0.5rem 0 0; font-size: 0.85rem; }
  .row { display: flex; gap: 0.4rem; align-items: center; }
  .grow { flex: 1; min-width: 0; }
  .value { width: 6rem; flex: none; }
  .row { flex-wrap: wrap; }
  .key { min-width: 8rem; font-size: 0.85rem; }
  .check { display: flex; gap: 0.4rem; align-items: center; font-size: 0.9rem; }
  input:not([type="checkbox"]) { padding: 0.5rem; font-size: 1rem; min-width: 0; }
  select { padding: 0.4rem 0.5rem; min-width: 0; }
  .x { min-width: 2rem; }
  code { overflow-wrap: anywhere; font-size: 0.8rem; }
  button.on { background: var(--primary); color: var(--on-primary); }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); }
</style>
