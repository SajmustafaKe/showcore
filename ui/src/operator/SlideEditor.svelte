<script lang="ts">
  import { onMount, tick } from "svelte";
  import { pickMedia, saveShow } from "../lib/api";
  import { trapTab } from "../lib/dialog";
  import { t } from "../lib/i18n.svelte";
  import FrameView from "../lib/FrameView.svelte";
  import { inview } from "../lib/inview";
  import Icon from "../lib/Icon.svelte";
  import type { Align, DeckSlide, Frame, SlideBox, Theme } from "../lib/types";

  // The show and slide editor (FreeShow's editor, reduced to what a service needs): a list of slides,
  // a canvas where text boxes are dragged and resized, and an inspector for the selected box or slide.
  // The canvas draws with FrameView, so it shows exactly what the audience output will draw.
  let {
    title: startTitle,
    slides: startSlides,
    showId: startShowId,
    theme,
    aspect,
    applyLabel,
    apply,
    close,
  }: {
    title: string;
    slides: DeckSlide[];
    showId: number | null;
    theme: Theme;
    aspect: number;
    applyLabel: string;
    apply: (title: string, slides: DeckSlide[]) => Promise<void>;
    close: () => void;
  } = $props();

  const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
  // The editor works on its own copy; the props are only where it starts.
  // svelte-ignore state_referenced_locally
  let title = $state(startTitle);
  // svelte-ignore state_referenced_locally
  let slides = $state<DeckSlide[]>(startSlides.length ? clone(startSlides) : [{ text: "" }]);
  // svelte-ignore state_referenced_locally
  let showId = $state(startShowId);
  let cur = $state(0);
  // Thumbnails are drawn only while they are near the visible part of the list.
  let near = $state<Record<number, boolean>>({});
  let sel = $state<number | null>(null);
  let error = $state("");
  let note = $state("");
  let busy = $state(false);
  let dialog: HTMLElement;
  let canvas: HTMLElement;
  let keep = $state<HTMLButtonElement>();
  const snapshotOf = () => JSON.stringify({ title, slides });
  // What was last saved or loaded; anything else is unsaved work.
  // svelte-ignore state_referenced_locally
  let saved = $state(snapshotOf());
  const dirty = $derived(snapshotOf() !== saved);
  let confirming = $state(false);
  /** Closing with unsaved edits asks first. */
  async function leave() {
    if (!dirty) return close();
    confirming = true;
    await tick();
    keep?.focus();
  }
  // The last delete, kept until the next edit so a slip of the Delete key is not final.
  let trash = $state<{ slides: DeckSlide[]; cur: number; after: string; what: string } | null>(null);
  const undoable = $derived(trash && trash.after === JSON.stringify(slides) ? trash : null);
  function deleted(before: DeckSlide[], what: string) {
    trash = { slides: before, cur, after: JSON.stringify(slides), what };
  }
  function restore() {
    const u = undoable; // assigning slides makes the derived value null
    if (!u) return;
    slides = u.slides;
    cur = Math.min(u.cur, slides.length - 1);
    sel = null;
    trash = null;
  }
  const opener = document.activeElement as HTMLElement | null;
  onMount(() => {
    dialog.focus();
    return () => opener?.focus();
  });

  const slide = $derived(slides[cur]);
  const box = $derived(sel !== null ? (slide?.boxes?.[sel] ?? null) : null);
  const MIN = 40;

  function frameOf(s: DeckSlide): Frame {
    const text = s.boxes?.length ? s.boxes.map((b) => b.text).join("\n") : s.text;
    return {
      title: null,
      lines: text.split("\n").filter(Boolean).map((l) => ({ number: null, text: l })),
      theme,
      countdown_to: null,
      alert: null,
      ink: [],
      lower_third: false,
      transparent: false,
      second: null,
      media: s.image ? { kind: "image", src: s.image, paused: false, seq: 0 } : null,
      boxes: clone(s.boxes ?? []),
      fill: s.color ?? null,
      timer: null,
      poll: null,
    };
  }

  const attempt = async (f: () => Promise<unknown>) => {
    busy = true;
    note = "";
    try {
      await f();
      error = "";
    } catch (e) {
      error = String(e);
    }
    busy = false;
  };

  // Slide list
  function addSlide() {
    slides.splice(cur + 1, 0, { text: "" });
    cur += 1;
    sel = null;
  }
  function duplicateSlide() {
    slides.splice(cur + 1, 0, clone(slide));
    cur += 1;
    sel = null;
  }
  function removeSlide() {
    if (slides.length < 2) return;
    const before = clone(slides);
    slides.splice(cur, 1);
    deleted(before, t("Slide deleted."));
    cur = Math.min(cur, slides.length - 1);
    sel = null;
  }
  function moveSlide(by: -1 | 1) {
    const to = cur + by;
    if (to < 0 || to >= slides.length) return;
    slides.splice(to, 0, slides.splice(cur, 1)[0]);
    cur = to;
  }

  // Boxes
  function addBox() {
    // Re-read after assigning: the assignment expression yields the raw array, not the reactive one.
    slide.boxes ??= [];
    const boxes = slide.boxes;
    // The slide's plain text becomes its first box, so nothing typed is lost by laying it out.
    const first = !boxes.length && slide.text.trim();
    boxes.push({ text: first ? slide.text : t("Text"), x: 100, y: first ? 100 : 380, w: 800, h: first ? 800 : 240, size: 90, align: "center" });
    if (first) slide.text = "";
    sel = boxes.length - 1;
  }
  function removeBox() {
    if (sel === null) return;
    const before = clone(slides);
    slide.boxes?.splice(sel, 1);
    sel = null;
    deleted(before, t("Text box deleted."));
  }
  const patch = (p: Partial<SlideBox>) => box && Object.assign(box, p);
  const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Math.round(n)));

  // Dragging: per-mille of the canvas, so the result is the same at any canvas size.
  let drag: { mode: "move" | "size"; i: number; px: number; py: number; b: SlideBox; x: number; y: number; w: number; h: number } | null = null;
  function down(e: PointerEvent, i: number, mode: "move" | "size") {
    const b = slide.boxes![i];
    sel = i;
    drag = { mode, i, px: e.clientX, py: e.clientY, b, x: b.x, y: b.y, w: b.w, h: b.h };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.stopPropagation();
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    const r = canvas.getBoundingClientRect();
    const dx = ((e.clientX - drag.px) / r.width) * 1000;
    const dy = ((e.clientY - drag.py) / r.height) * 1000;
    const b = drag.b;
    if (drag.mode === "move") {
      b.x = clamp(drag.x + dx, 0, 1000 - b.w);
      b.y = clamp(drag.y + dy, 0, 1000 - b.h);
    } else {
      b.w = clamp(drag.w + dx, MIN, 1000 - b.x);
      b.h = clamp(drag.h + dy, MIN, 1000 - b.y);
    }
  }
  const up = () => (drag = null);
  function key(e: KeyboardEvent, i: number) {
    const b = slide.boxes![i];
    const step = e.shiftKey ? 20 : 5;
    const by: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (by[e.key]) {
      e.preventDefault();
      if (e.altKey) {
        b.w = clamp(b.w + by[e.key][0], MIN, 1000 - b.x);
        b.h = clamp(b.h + by[e.key][1], MIN, 1000 - b.y);
      } else {
        b.x = clamp(b.x + by[e.key][0], 0, 1000 - b.w);
        b.y = clamp(b.y + by[e.key][1], 0, 1000 - b.h);
      }
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      removeBox();
    }
  }

  async function picture() {
    const [pick] = await pickMedia(true);
    if (pick) slide.image = pick.src;
  }

  const finish = () => attempt(async () => {
    await apply(title.trim() || t("Slides"), clone(slides));
    close();
  });
  const toLibrary = () => attempt(async () => {
    showId = await saveShow(showId, title.trim() || t("Slides"), clone(slides));
    note = t("Saved to the library.");
    saved = snapshotOf();
  });
  const ALIGN: [Align, string][] = [["left", "Left"], ["center", "Center"], ["right", "Right"]];
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && !drag) confirming ? (confirming = false) : leave();
    // Cmd/Ctrl+Z takes back a delete, except while typing, where it belongs to the field.
    else if (e.key === "z" && (e.metaKey || e.ctrlKey) && undoable && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) {
      e.preventDefault();
      restore();
    }
  }}
/>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && leave()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="slide-editor-title" tabindex="-1" bind:this={dialog} onkeydown={(e) => trapTab(e, dialog)}>
    <header>
      <h2 id="slide-editor-title">{t("Slide editor")}</h2>
      <input class="grow" aria-label={t("Show title")} placeholder={t("Show title")} bind:value={title} />
      <button onclick={leave} aria-label={t("Close")}><Icon name="x" size={14} /></button>
    </header>

    <div class="body">
      <div class="list" role="listbox" aria-label={t("Slides")}>
        {#each slides as s, i}
          <button class="thumb" class:on={i === cur} role="option" aria-selected={i === cur} aria-label={`${t("Slide")} ${i + 1}`} onclick={() => ((cur = i), (sel = null))} style:aspect-ratio={aspect} use:inview={(v) => (near[i] = v)}>
            <span class="n">{i + 1}</span>
            <span class="pic" aria-hidden="true">{#if near[i]}<FrameView frame={frameOf(s)} />{/if}</span>
          </button>
        {/each}
        <div class="listbar">
          <button onclick={addSlide} title={t("Add slide")} aria-label={t("Add slide")}><Icon name="plus" size={14} /></button>
          <button onclick={duplicateSlide}>{t("Copy")}</button>
          <button onclick={() => moveSlide(-1)} disabled={cur === 0} aria-label={t("Move up")}>↑</button>
          <button onclick={() => moveSlide(1)} disabled={cur === slides.length - 1} aria-label={t("Move down")}>↓</button>
          <button onclick={removeSlide} disabled={slides.length < 2} aria-label={t("Delete slide")} title={t("Delete slide")}><Icon name="x" size={14} /></button>
        </div>
      </div>

      <div class="stage">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="canvas" bind:this={canvas} style:aspect-ratio={aspect} onpointerdown={() => (sel = null)} onpointermove={move} onpointerup={up}>
          <FrameView frame={frameOf(slide)} />
          <div class="overlay">
            {#each slide.boxes ?? [] as b, i}
              <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
              <div
                class="handle"
                class:sel={sel === i}
                role="button"
                tabindex="0"
                aria-label={`${t("Text box")} ${i + 1}: ${b.text.slice(0, 30)}`}
                aria-pressed={sel === i}
                style:left="{b.x / 10}%"
                style:top="{b.y / 10}%"
                style:width="{b.w / 10}%"
                style:height="{b.h / 10}%"
                onpointerdown={(e) => down(e, i, "move")}
                onfocus={() => (sel = i)}
                onkeydown={(e) => key(e, i)}
              >
                {#if sel === i}
                  <span class="grip" onpointerdown={(e) => down(e, i, "size")} role="presentation"></span>
                {/if}
              </div>
            {/each}
          </div>
        </div>
        <p class="muted">{t("Drag a box to move it, drag its corner to resize. Arrow keys nudge it; Alt+arrows resize.")}</p>
      </div>

      <div class="inspector">
        {#if box}
          <h3>{t("Text box")}</h3>
          <textarea rows="4" aria-label={t("Text")} value={box.text} oninput={(e) => patch({ text: e.currentTarget.value })}></textarea>
          <label>{t("Size")}
            <input type="range" min="2" max="30" value={Math.round(box.size / 10)} oninput={(e) => patch({ size: Number(e.currentTarget.value) * 10 })} />
          </label>
          <div class="seg" role="group" aria-label={t("Align")}>
            {#each ALIGN as [a, name]}
              <button class:on={box.align === a} aria-pressed={box.align === a} onclick={() => patch({ align: a })}>{t(name)}</button>
            {/each}
          </div>
          <div class="row">
            <button class:on={box.bold} aria-pressed={!!box.bold} onclick={() => patch({ bold: !box.bold })}><b>B</b></button>
            <button class:on={box.italic} aria-pressed={!!box.italic} onclick={() => patch({ italic: !box.italic })}><i>I</i></button>
            <label class="inline">{t("Colour")} <input type="color" value={box.color ?? theme.text_color} oninput={(e) => patch({ color: e.currentTarget.value })} /></label>
            {#if box.color}<button onclick={() => patch({ color: undefined })}>{t("Theme colour")}</button>{/if}
          </div>
          <button onclick={removeBox}>{t("Delete text box")}</button>
        {:else}
          <h3>{t("Slide")} {cur + 1}</h3>
          {#if !slide.boxes?.length}
            <textarea rows="5" aria-label={t("Slide text")} placeholder={t("Slide text (fitted to the screen)")} bind:value={slide.text}></textarea>
          {/if}
          <button onclick={addBox}>{slide.boxes?.length ? t("Add text box") : t("Position text freely")}</button>
          <div class="row">
            <label class="inline">{t("Background")} <input type="color" value={slide.color ?? "#000000"} oninput={(e) => (slide.color = e.currentTarget.value)} /></label>
            {#if slide.color}<button onclick={() => (slide.color = undefined)}>{t("Theme background")}</button>{/if}
          </div>
          <div class="row">
            <button onclick={() => attempt(picture)}>{t("Picture…")}</button>
            {#if slide.image}<button onclick={() => (slide.image = undefined)}>{t("Remove picture")}</button>{/if}
          </div>
        {/if}
      </div>
    </div>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if note}<p class="muted" role="status">{note}</p>{/if}
    {#if undoable}
      <p class="muted" role="status">{undoable.what} <button class="link" onclick={restore}>{t("Undo")}</button></p>
    {/if}
    {#if confirming}
      <div class="confirm" role="alert">
        <span>{t("Discard your changes to these slides?")}</span>
        <button bind:this={keep} onclick={() => (confirming = false)}>{t("Keep editing")}</button>
        <button class="danger" onclick={close}>{t("Discard")}</button>
      </div>
    {/if}
    <footer>
      <button onclick={toLibrary} disabled={busy}>{showId === null ? t("Save to library") : t("Update library copy")}</button>
      <span class="grow"></span>
      <button onclick={leave}>{t("Cancel")}</button>
      <button class="primary" disabled={busy} onclick={finish}>{applyLabel}</button>
    </footer>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); }
  .dialog { width: min(68rem, 96vw); max-height: 94vh; overflow-y: auto; padding: 1rem; background: var(--surface-app); border: 1px solid var(--outline-2); border-radius: 12px; box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5); display: flex; flex-direction: column; gap: 0.6rem; }
  .dialog:focus { outline: none; }
  header, footer, .row, .listbar { display: flex; align-items: center; gap: 0.4rem; flex-wrap: wrap; }
  h2 { margin: 0; font-size: 1.1rem; white-space: nowrap; }
  h3 { margin: 0; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--ink-6); }
  .grow { flex: 1; min-width: 6rem; }
  .body { display: grid; grid-template-columns: 9.5rem minmax(0, 1fr) 15rem; gap: 0.75rem; align-items: start; }
  .list { display: flex; flex-direction: column; gap: 0.4rem; max-height: 60vh; overflow-y: auto; padding: 2px; }
  .thumb { flex: none; position: relative; padding: 0; border: 2px solid var(--outline-2); border-radius: 8px; overflow: hidden; width: 100%; background: var(--slide-base); cursor: pointer; }
  .thumb.on { border-color: var(--primary); }
  .thumb .pic { position: absolute; inset: 0; pointer-events: none; }
  .thumb .n { position: absolute; left: 4px; top: 2px; z-index: 1; font-size: 0.75rem; color: var(--on-slide); text-shadow: 0 0 3px var(--slide-base); }
  .listbar button { padding: 0.25rem 0.5rem; }
  .stage { min-width: 0; }
  .canvas { position: relative; width: 100%; background: var(--slide-base); border-radius: 8px; overflow: hidden; touch-action: none; }
  .canvas > :global(.box) { position: absolute; inset: 0; pointer-events: none; }
  .overlay { position: absolute; inset: 0; }
  .handle { position: absolute; box-sizing: border-box; border: 1px dashed rgba(255, 255, 255, 0.5); cursor: move; touch-action: none; }
  .handle.sel { border: 2px solid var(--primary); }
  .handle:focus-visible { outline: 2px solid var(--on-slide); outline-offset: 2px; }
  .grip { position: absolute; right: -9px; bottom: -9px; width: 18px; height: 18px; background: var(--primary); border: 2px solid var(--on-slide); border-radius: 3px; cursor: nwse-resize; }
  .inspector { display: flex; flex-direction: column; gap: 0.5rem; }
  .inspector label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.85rem; color: var(--ink-6); }
  .inspector label.inline { flex-direction: row; align-items: center; gap: 0.4rem; }
  .seg { display: flex; }
  .seg button { flex: 1; border-radius: 0; }
  .seg button:first-child { border-radius: 8px 0 0 8px; }
  .seg button:last-child { border-radius: 0 8px 8px 0; }
  button.on { background: var(--primary); color: var(--on-primary); }
  input, textarea { padding: 0.45rem; box-sizing: border-box; }
  input[type="color"] { padding: 0; width: 2.2rem; height: 1.8rem; }
  textarea { width: 100%; resize: vertical; }
  button { cursor: pointer; }
  footer { justify-content: flex-end; }
  .primary { background: var(--primary); color: var(--on-primary); border: 0; border-radius: 8px; padding: 0.5rem 0.9rem; }
  .muted { color: var(--ink-5); margin: 0.3rem 0 0; font-size: 0.8rem; }
  .error { color: var(--danger); margin: 0; }
  .confirm { display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap; padding: 0.5rem 0.75rem; border: 1px solid var(--danger); border-radius: 8px; }
  .confirm span { flex: 1; }
  .danger { color: var(--danger); border-color: var(--danger); }
  .link { border: 0; background: none; box-shadow: none; text-decoration: underline; padding: 0; }
  /* Two-tone edges, so a box shows on a dark slide and on a light one. */
  .handle { box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.55); }
  .handle.sel { box-shadow: 0 0 0 2px rgba(255, 255, 255, 0.95), inset 0 0 0 1px rgba(0, 0, 0, 0.5); }
</style>
