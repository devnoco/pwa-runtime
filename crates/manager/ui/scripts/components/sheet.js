import { h, mount } from "../dom.js";

const CLOSE_MS = 300;

export function openSheet(label) {
  const content = h("div");
  const panel = h(
    "div",
    { class: "sheet", role: "dialog", "aria-modal": "true", "aria-label": label },
    h("div", { class: "sheet__handle", "aria-hidden": "true" }),
    content,
  );
  const backdrop = h("div", { class: "sheet-backdrop" });
  const previousFocus = document.activeElement;

  const onKey = (event) => {
    if (event.key === "Escape") close();
  };

  function close() {
    document.removeEventListener("keydown", onKey);
    panel.classList.remove("is-open");
    backdrop.classList.remove("is-open");
    setTimeout(() => {
      panel.remove();
      backdrop.remove();
      previousFocus?.focus?.();
    }, CLOSE_MS);
  }

  function show(node) {
    mount(content, node);
    content.querySelector("button")?.focus();
  }

  backdrop.addEventListener("click", close);
  document.addEventListener("keydown", onKey);
  document.body.append(backdrop, panel);
  requestAnimationFrame(() => {
    backdrop.classList.add("is-open");
    panel.classList.add("is-open");
  });

  return { show, close };
}
