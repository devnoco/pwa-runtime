import { h, mount } from "./dom.js";

const site = {
  icon: document.getElementById("site-icon"),
  title: document.getElementById("site-title"),
  origin: document.getElementById("site-origin"),
};
const result = document.getElementById("result");

export function showSite({ title, origin, icon }) {
  site.title.textContent = title || origin;
  site.origin.textContent = origin;
  site.icon.hidden = !icon;
  if (icon) site.icon.src = icon;
}

export function showMessage(text, { tone, code } = {}) {
  mount(
    result,
    h("p", { class: tone ? `message message--${tone}` : "message" }, text, code ? h("code", {}, code) : null),
  );
}

export function showActions(text, buttons, { tone, option } = {}) {
  mount(
    result,
    text ? h("p", { class: tone ? `message message--${tone}` : "message" }, text) : null,
    option,
    h(
      "div",
      { class: "actions" },
      ...buttons.map(({ label, variant = "solid", onClick }) =>
        h("button", { class: `btn btn--${variant}`, type: "button", onclick: onClick }, label),
      ),
    ),
  );
}

export function setBusy(busy) {
  for (const button of result.querySelectorAll("button")) button.disabled = busy;
}
