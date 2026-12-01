import { h } from "../dom.js";

export function createCheckbox({ label, detail, hint, tone, checked = false, disabled = false, onChange }) {
  const node = h(
    "button",
    {
      class: tone ? `check check--${tone}` : "check",
      type: "button",
      role: "checkbox",
      "aria-checked": String(checked && !disabled),
      disabled: disabled ? "" : null,
    },
    h("span", { class: "check__mark", "aria-hidden": "true" }),
    h("span", { class: "check__text" }, label, hint ? h("span", { class: "check__hint" }, hint) : null),
    detail ? h("span", { class: "check__detail" }, detail) : null,
  );
  const isChecked = () => node.getAttribute("aria-checked") === "true";
  node.addEventListener("click", () => {
    node.setAttribute("aria-checked", String(!isChecked()));
    onChange?.(isChecked());
  });
  return { node, isChecked };
}
