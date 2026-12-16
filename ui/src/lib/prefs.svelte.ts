export type Layout = "a" | "b" | "c";
export type Theme = "dark" | "light" | "system";

const read = <T extends string>(key: string, ok: readonly T[], fallback: T): T => {
  const v = typeof localStorage === "undefined" ? null : localStorage.getItem(key);
  return ok.includes(v as T) ? (v as T) : fallback;
};

// Saved column widths in px; 0 means the layout default.
const readPx = (key: string) => {
  const n = Number(typeof localStorage === "undefined" ? 0 : localStorage.getItem(key));
  return n >= 180 && n <= 900 ? n : 0;
};

export const prefs = $state<{ layout: Layout; theme: Theme; cue: boolean; updateCheck: boolean; svc: number; out: number }>({
  layout: read("layout", ["a", "b", "c"], "a"),
  theme: read("theme", ["dark", "light", "system"], "dark"),
  cue: read("cue", ["on", "off"], "on") === "on",
  updateCheck: read("updateCheck", ["on", "off"], "on") === "on",
  svc: readPx("colSvc"),
  out: readPx("colOut"),
});

const media = matchMedia("(prefers-color-scheme: dark)");

function apply() {
  const root = document.documentElement;
  root.dataset.layout = prefs.layout;
  root.dataset.theme = prefs.theme === "system" ? (media.matches ? "dark" : "light") : prefs.theme;
}

export function setLayout(layout: Layout) {
  prefs.layout = layout;
  localStorage.setItem("layout", layout);
  apply();
}

export function setTheme(theme: Theme) {
  prefs.theme = theme;
  localStorage.setItem("theme", theme);
  apply();
}

export function setCue(cue: boolean) {
  prefs.cue = cue;
  localStorage.setItem("cue", cue ? "on" : "off");
}

export function setUpdateCheck(on: boolean) {
  prefs.updateCheck = on;
  localStorage.setItem("updateCheck", on ? "on" : "off");
}

export function setColumn(which: "svc" | "out", px: number) {
  const v = px ? Math.min(600, Math.max(180, Math.round(px))) : 0;
  prefs[which] = v;
  localStorage.setItem(which === "svc" ? "colSvc" : "colOut", String(v));
}

apply();
media.addEventListener("change", apply);
