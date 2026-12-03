// Takes elements away like a drop of water drying up: their content shrinks, blurs and fades, then the
// space they took closes (see .vanish in layout.css). Resolves once they are gone.

const DURATION_MS = 550;

export function vanish(nodes) {
  const targets = nodes.filter(Boolean);
  if (!targets.length || matchMedia("(prefers-reduced-motion: reduce)").matches) return Promise.resolve();
  for (const node of targets) {
    node.style.height = `${node.offsetHeight}px`;
    node.classList.add("vanish");
  }
  // Start closing from the measured height.
  void document.body.offsetHeight;
  for (const node of targets) node.classList.add("vanish--closing");
  return new Promise((resolve) => setTimeout(resolve, DURATION_MS));
}
