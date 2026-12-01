import { h } from "./dom.js";

export function createCheckbox({ label, checked = false, onChange }) {
  const node = h(
    "button",
    { class: "check", type: "button", role: "checkbox", "aria-checked": String(checked) },
    h("span", { class: "check__mark", "aria-hidden": "true" }),
    h("span", { class: "check__text" }, label),
  );
  const isChecked = () => node.getAttribute("aria-checked") === "true";
  node.addEventListener("click", () => {
    node.setAttribute("aria-checked", String(!isChecked()));
    onChange?.(isChecked());
  });
  return { node, isChecked };
}
