/** Keeps Tab inside a modal dialog, so the page behind never takes focus. */
export function trapTab(e: KeyboardEvent, dialog: HTMLElement) {
  if (e.key !== "Tab") return;
  const all = [...dialog.querySelectorAll<HTMLElement>("button, input, select, textarea, a[href]")].filter((el) => !el.hasAttribute("disabled"));
  const [first, last] = [all[0], all[all.length - 1]];
  const at = document.activeElement;
  if (e.shiftKey && (at === first || at === dialog)) (e.preventDefault(), last.focus());
  else if (!e.shiftKey && at === last) (e.preventDefault(), first.focus());
}
