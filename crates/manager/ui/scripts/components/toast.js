import { h } from "../dom.js";

const VISIBLE_MS = 2600;

export function createToast() {
  const node = h("div", { class: "toast", role: "status" });
  document.body.append(node);
  let timer;

  return function show(text) {
    node.textContent = text;
    node.classList.add("is-visible");
    clearTimeout(timer);
    timer = setTimeout(() => node.classList.remove("is-visible"), VISIBLE_MS);
  };
}
