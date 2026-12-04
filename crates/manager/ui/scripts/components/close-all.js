import { t } from "../i18n/index.js";
import { h } from "../dom.js";

/** Asks before closing every open app; the manager stays open. */
export function closeAllConfirm(count, { onCancel, onConfirm }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("closeAll.title", { count })),
    h("p", { class: "sheet__desc" }, t("closeAll.desc")),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      h("button", { class: "btn btn--large btn--primary", type: "button", onclick: (e) => onConfirm(e.currentTarget) }, t("closeAll.confirm")),
    ),
  );
}