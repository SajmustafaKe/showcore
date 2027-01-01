import { Marked } from "marked";
import guide from "../../../docs/user-guide.md?raw";
import reference from "../../../docs/reference.md?raw";
import updating from "../../../docs/updating.md?raw";

// The in-app Help is the docs/ folder, split at each "## " heading, so the
// guide and the Help window never disagree.
export type Section = { id: string; group: string; title: string; body: string };

export const slug = (s: string) => s.toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "-");

function split(group: string, src: string, introTitle?: string): Section[] {
  const [intro, ...parts] = src.split(/^## /m);
  const clean = (s: string) =>
    s.split("\n").filter((l) => l.trim() !== "---" && !l.startsWith("Contents:")).join("\n").trim();
  const [h1, ...rest] = intro.split("\n");
  const found: [string, string][] = [[introTitle ?? h1.replace(/^# /, ""), rest.join("\n")]];
  for (const p of parts) {
    const nl = p.indexOf("\n");
    found.push([p.slice(0, nl).trim(), p.slice(nl + 1)]);
  }
  return found
    .map(([title, body]) => ({ id: group + ":" + slug(title), group, title, body: clean(body) }))
    .filter((s) => s.body && !s.title.startsWith("For maintainers"));
}

export const sections: Section[] = [
  ...split("User guide", guide, "Start here"),
  ...split("Reference", reference),
  ...split("Updates", updating),
];

const files: Record<string, string> = { "user-guide.md": "User guide", "reference.md": "Reference", "updating.md": "Updates" };

// A link inside the docs: "#anchor", "reference.md" or "reference.md#anchor".
function target(href: string): string | undefined {
  if (/^[a-z]+:/i.test(href)) return undefined;
  const [file, anchor] = href.split("#");
  const group = files[file];
  if (anchor) return sections.find((s) => slug(s.title) === anchor && (!group || s.group === group))?.id;
  return sections.find((s) => s.group === group)?.id;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");

const md = new Marked({
  renderer: {
    image: () => "", // the screenshots are not bundled into the app
    link({ href, tokens }) {
      const text = this.parser.parseInline(tokens);
      const id = target(href);
      if (id) return `<a href="#" data-go="${esc(id)}">${text}</a>`;
      return /^(https?|mailto):/.test(href) ? `${text} (${esc(href)})` : text;
    },
  },
});

export const render = (body: string): string => md.parse(body) as string;

export function search(q: string): Section[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  return sections.filter((s) => {
    const hay = (s.title + " " + s.body).toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}
