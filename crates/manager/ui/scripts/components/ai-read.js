import { t } from "../i18n/index.js";
import { h } from "../dom.js";

/** Asks before letting AI assistants read an app's page. */
export function aiReadConfirm(app, { onCancel, onConfirm }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("aiRead.title", { name: app.name })),
    h("p", { class: "sheet__desc" }, t("aiRead.desc")),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      h("button", { class: "btn btn--large btn--primary", type: "button", onclick: (e) => onConfirm(e.currentTarget) }, t("aiRead.allow")),
    ),
  );
}
