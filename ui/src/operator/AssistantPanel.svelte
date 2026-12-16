<script lang="ts">
  import { tick } from "svelte";
  import { assistantApply, assistantAsk, assistantConfig, type AssistantMsg, type Proposal } from "../lib/api";
  import AssistantSettings from "./AssistantSettings.svelte";
  import { t } from "../lib/i18n.svelte";

  // A chat that turns plain requests into changes. Nothing happens until the operator accepts a change.
  // It lives in the library column, so the service and the live output stay in view while it answers.
  let { active, heard, live }: { active: boolean; heard: string; live: string } = $props();

  type Turn = { role: "user" | "assistant"; text: string; proposals: Proposal[]; notes: string[]; state: Record<number, string>; live: string; moved: boolean };
  let turns = $state<Turn[]>([]);
  let draft = $state("");
  let busy = $state(false);
  let ready = $state(true);
  let error = $state("");
  let useHeard = $state(false);
  let shown = $state<Record<string, boolean>>({});
  let log = $state<HTMLElement>();
  let box = $state<HTMLTextAreaElement>();

  const refresh = async () => {
    const c = await assistantConfig();
    ready = !!c.provider && c.has_key && !!c.model;
  };

  // Opening the tab re-reads the settings and puts the cursor in the message box.
  $effect(() => {
    if (!active) return;
    void refresh().then(tick).then(() => box?.focus());
  });

  /** A live action says what it will do on screen; the rest say what they add. */
  function describe(p: Proposal): string {
    switch (p.kind) {
      case "add_song": return `${t("Add song")}: ${p.title}`;
      case "new_song": return `${t("Add new song")}: ${p.title}`;
      case "update_song": return `${t("Replace lyrics of")}: ${p.title}`;
      case "translate": return `${t("Set translation of")}: ${p.title}`;
      case "add_passage": return `${t("Add passage")}: ${p.label}`;
      case "add_text": return `${t("Add text")}: ${p.title}`;
      case "do": {
        const [verb, n] = p.action.split(":");
        if (verb === "next") return t("Go to the next slide");
        if (verb === "prev") return t("Go back one slide");
        if (verb === "clear") return t("Blank the screen");
        if (verb === "undo") return t("Take back the last edit");
        if (verb === "slide" && n) return `${t("Show slide")} ${n}`;
        if (verb === "item" && n) return `${t("Go live with item")} ${n}`;
        if (verb === "obs") return `${t("Switch OBS to")} ${p.action.slice(4)}`;
        return p.action;
      }
    }
  }
  const preview = (p: Proposal) => (p.kind === "new_song" || p.kind === "update_song" ? p.lyrics : p.kind === "translate" ? p.translation : p.kind === "add_text" ? p.text : "");
  /** Live actions change what the room sees at once. */
  const onAir = (p: Proposal) => p.kind === "do" && !/^(undo)$/.test(p.action);
  /** "Slide 3" meant the slide on screen when it was asked; once the operator moves, it is out of date. */
  const stale = (turn: Turn, p: Proposal) => p.kind === "do" && /^(next|prev|slide|item)/.test(p.action) && !turn.moved && turn.live !== live;

  async function send(said?: string) {
    const text = (said ?? draft).trim();
    if (!text || busy) return;
    error = "";
    turns.push({ role: "user", text, proposals: [], notes: [], state: {}, live, moved: false });
    if (said === undefined) draft = "";
    busy = true;
    try {
      const messages: AssistantMsg[] = turns.filter((x) => x.text).map((x) => ({ role: x.role, content: x.text }));
      const a = await assistantAsk(messages, useHeard ? heard : "");
      turns.push({ role: "assistant", text: a.reply, proposals: a.proposals, notes: a.notes, state: {}, live, moved: false });
    } catch (e) {
      error = String(e);
    }
    busy = false;
    await tick();
    if (log) log.scrollTop = log.scrollHeight;
    box?.focus();
  }

  /** Returns false when it failed, so "Accept all" stops at the first problem. */
  async function accept(turn: Turn, i: number) {
    if (turn.state[i] === "done") return true;
    if (stale(turn, turn.proposals[i])) return false;
    try {
      await assistantApply(turn.proposals[i]);
      turn.state[i] = "done";
      if (onAir(turn.proposals[i])) turn.moved = true;
      return true;
    } catch (e) {
      turn.state[i] = String(e);
      return false;
    }
  }
  /** Keeps the keyboard where it was: on the next change waiting for an answer, else the message box. */
  async function settle(turn: Turn) {
    await tick();
    const k = turns.indexOf(turn);
    (log?.querySelector<HTMLElement>(`[data-turn="${k}"] .accept`) ?? box)?.focus();
  }
  async function acceptOne(turn: Turn, i: number) {
    await accept(turn, i);
    await settle(turn);
  }
  async function acceptAll(turn: Turn) {
    for (let i = 0; i < turn.proposals.length; i++) if (!(await accept(turn, i))) break;
    await settle(turn);
  }
  const open = (turn: Turn) => turn.proposals.filter((p, i) => turn.state[i] !== "done" && !stale(turn, p)).length;
  const clear = () => {
    turns = [];
    error = "";
    box?.focus();
  };
</script>

<section class="panel" aria-label={t("Assistant")}>
  {#if !ready}
    <p class="muted" role="status">{t("Connect a model to start: choose a provider and paste your key.")}</p>
    <AssistantSettings onsaved={refresh} />
  {:else}
    <div class="log" role="log" aria-live="polite" aria-label={t("Conversation")} bind:this={log}>
      {#if !turns.length}
        <p class="muted">{t("Try: Sunday service with Amazing Grace, John 3:16-18, then the offering.")}</p>
      {:else}
        <button class="quiet" onclick={clear}>{t("Clear chat")}</button>
      {/if}
      {#each turns as turn, k}
        <div class="turn {turn.role}" data-turn={k}>
          {#if turn.text}<p>{turn.text}</p>{/if}
          {#each turn.proposals as p, i}
            <div class="prop">
              <div class="row">
                <span>{describe(p)}</span>
                {#if turn.state[i] === "done"}
                  <span class="muted" role="status">{t("Done")}</span>
                {:else if stale(turn, p)}
                  <span class="muted">{t("Out of date. Ask again.")}</span>
                {:else}
                  <button class="accept" class:air={onAir(p)} onclick={() => acceptOne(turn, i)}>{onAir(p) ? t("Show now") : t("Accept")}</button>
                {/if}
              </div>
              {#if preview(p)}
                <button class="quiet" aria-expanded={!!shown[`${k}.${i}`]} onclick={() => (shown[`${k}.${i}`] = !shown[`${k}.${i}`])}>{shown[`${k}.${i}`] ? t("Hide text") : t("Show text")}</button>
                {#if shown[`${k}.${i}`]}<pre>{preview(p)}</pre>{/if}
              {/if}
              {#if turn.state[i] && turn.state[i] !== "done"}<div class="error" role="alert">{t("This did not work.")} {turn.state[i]}</div>{/if}
            </div>
          {/each}
          {#if open(turn) > 1}
            <button onclick={() => acceptAll(turn)}>{t("Accept all")}</button>
          {/if}
          {#each turn.notes as n}<div class="muted">{t("Not suggested")}: {n}</div>{/each}
        </div>
      {/each}
      {#if busy}<div class="muted" role="status">{t("Thinking…")}</div>{/if}
    </div>
    {#if error}<div class="error" role="alert">{error}</div>{/if}
    <div class="compose">
      <button onclick={() => send(t("What slide should come next?"))} disabled={busy}>{t("Suggest the next slide")}</button>
      <textarea
        rows="2"
        bind:this={box}
        aria-label={t("Message to the Assistant")}
        placeholder={t("Ask for songs, passages or changes")}
        bind:value={draft}
        onkeydown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
            e.preventDefault();
            send();
          }
        }}
      ></textarea>
      <div class="row">
        {#if heard}
          <label class="check muted"><input type="checkbox" bind:checked={useHeard} /> {t("Include what the microphone just heard")}</label>
        {:else}
          <span></span>
        {/if}
        <button class="send" onclick={() => send()} disabled={busy || !draft.trim()}>{t("Send")}</button>
      </div>
    </div>
  {/if}
</section>

<style>
  .panel { display: flex; flex-direction: column; gap: 0.6rem; }
  .log { display: flex; flex-direction: column; gap: 0.6rem; }
  .turn { display: flex; flex-direction: column; gap: 0.4rem; padding: 0.6rem 0.75rem; border-radius: 8px; max-width: 95%; }
  .turn p { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .turn.user { align-self: flex-end; background: var(--surface-gray-2); }
  .turn.assistant { align-self: flex-start; background: var(--surface-card); border: 1px solid var(--outline-1); }
  .prop { border-top: 1px solid var(--outline-1); padding-top: 0.4rem; display: flex; flex-direction: column; gap: 0.3rem; align-items: flex-start; }
  .prop .row { align-self: stretch; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  button { min-height: 2rem; padding: 0.25rem 0.7rem; }
  /* Live actions change the screen at once; red marks what goes on air. */
  .accept.air { color: var(--danger); border-color: var(--danger); }
  .quiet { border: 0; background: none; box-shadow: none; color: var(--ink-5); font-size: 0.85rem; padding: 0 0.25rem; min-height: 1.75rem; align-self: flex-start; text-decoration: underline; }
  pre { margin: 0; white-space: pre-wrap; font: inherit; font-size: 0.85rem; max-height: 10rem; overflow-y: auto; align-self: stretch; }
  /* The library column scrolls; the message box stays at its foot. */
  .compose { position: sticky; bottom: 0; display: flex; flex-direction: column; gap: 0.4rem; padding: 0.5rem 0; background: var(--surface-app); }
  .compose > button:first-child { align-self: flex-start; }
  textarea { resize: none; padding: 0.5rem; font: inherit; min-width: 0; }
  .check { display: flex; gap: 0.4rem; align-items: center; }
  .muted { color: var(--ink-5); font-size: 0.85rem; margin: 0; }
  .error { color: var(--danger); font-size: 0.9rem; }
</style>
