import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { createCheckbox } from "./checkbox.js";

export function deleteConfirm(app, { onCancel, onConfirm }) {
  const purge = createCheckbox({ label: t("delete.purge"), tone: "danger" });
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("delete.title", { name: app.name })),
    h("p", { class: "sheet__desc" }, t("delete.desc")),
    h("div", { class: "sheet__body" }, purge.node),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      h(
        "button",
        { class: "btn btn--large btn--danger", type: "button", onclick: () => onConfirm({ purge: purge.isChecked() }) },
        t("common.delete"),
      ),
    ),
  );
}
