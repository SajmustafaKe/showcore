/** Tells `set` whether the element is in (or near) its scrolling list, so off-screen thumbnails need not be drawn. */
export function inview(node: HTMLElement, set: (visible: boolean) => void) {
  const io = new IntersectionObserver(([e]) => set(e.isIntersecting), { root: node.closest(".list"), rootMargin: "300px 0px" });
  io.observe(node);
  return { destroy: () => io.disconnect() };
}
