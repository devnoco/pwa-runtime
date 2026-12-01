import { h } from "../dom.js";

export function appIcon(src) {
  return src ? h("img", { class: "app-icon", src, alt: "" }) : h("div", { class: "app-icon", "aria-hidden": "true" });
}
