import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { appIcon } from "./app-icon.js";

function version(label, icon, name) {
  return h(
    "div",
    { class: "update-compare__item" },
    h("span", { class: "update-compare__label" }, label),
    appIcon(icon),
    h("span", { class: "update-compare__name" }, name),
  );
}

export function updateConfirm(app, { icon, nextIcon }, { onCancel, onConfirm }) {
  const next = app.update;
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("update.title")),
    h("p", { class: "sheet__desc" }, t("update.desc", next)),
    h(
      "div",
      { class: "sheet__body update-compare" },
      version(t("update.now"), icon, app.name),
      version(t("update.next"), next.icon ? nextIcon : icon, next.name ?? app.name),
    ),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      h("button", { class: "btn btn--large btn--primary", type: "button", onclick: onConfirm }, t("update.confirm")),
    ),
  );
}
