import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { formatBytes } from "../format.js";

function pathBox(path) {
  return h("p", { class: "data-path", title: path }, path);
}

function footer(cancel, primary) {
  return h(
    "div",
    { class: "sheet__footer" },
    h("button", { class: "btn btn--large btn--gray", type: "button", onclick: cancel.onclick }, cancel.label),
    h("button", { class: "btn btn--large btn--primary", type: "button", onclick: (e) => primary.onclick(e.currentTarget) }, primary.label),
  );
}

/** Where app data is kept now. Moving it back is a quiet link, shown only once it has moved. */
export function dataLocationForm(location, { onPick, onDefault, onCancel }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("dataMove.title")),
    h("p", { class: "sheet__desc" }, t("dataMove.desc")),
    h(
      "div",
      { class: "sheet__body" },
      pathBox(location.path),
      location.moved
        ? h("button", { class: "sheet__link", type: "button", onclick: (e) => onDefault(e.currentTarget) }, t("dataMove.default"))
        : null,
    ),
    footer({ label: t("common.cancel"), onclick: onCancel }, { label: t("dataMove.pick"), onclick: onPick }),
  );
}

/** What a move will do, before the apps close for it. */
export function dataMoveConfirm(plan, { onBack, onConfirm }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("dataMove.confirmTitle")),
    h("p", { class: "sheet__desc" }, t("dataMove.confirmDesc", { size: formatBytes(plan.bytes) })),
    h("div", { class: "sheet__body" }, pathBox(plan.to)),
    footer({ label: t("common.back"), onclick: onBack }, { label: t("dataMove.confirm"), onclick: onConfirm }),
  );
}
