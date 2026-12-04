import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { formatBytes, hostOf } from "../format.js";
import { isOpen } from "../app-state.js";
import { appIcon } from "./app-icon.js";

function infoItem(label, detail) {
  return h("div", { class: "sheet-menu__item sheet-menu__item--static" }, h("span", {}, label), h("small", {}, detail));
}

function menuItem(label, onClick, { detail, danger } = {}) {
  return h(
    "button",
    { class: `sheet-menu__item${danger ? " sheet-menu__item--danger" : ""}`, type: "button", onclick: onClick },
    h("span", {}, label),
    detail ? h("small", {}, detail) : null,
  );
}

export function appActions(
  app,
  icon,
  { onOpen, onUpdate, onRename, onResetName, onChangeIcon, onResetIcon, onSleepAfter, onAiRead, onDelete },
  { sizesReady = true, memoryBytes } = {},
) {
  return h(
    "div",
    {},
    h(
      "div",
      { class: "sheet-app" },
      appIcon(icon),
      h("div", {}, h("h2", { class: "sheet__title" }, app.name), h("p", { class: "sheet__desc" }, hostOf(app.origin))),
    ),
    h(
      "div",
      { class: "sheet-menu" },
      app.update ? menuItem(t("actions.update"), onUpdate, { detail: t("actions.updateDetail", app.update) }) : null,
      menuItem(t("actions.rename"), onRename),
      app.customName ? menuItem(t("actions.resetName"), onResetName) : null,
      menuItem(t("actions.changeIcon"), onChangeIcon, { detail: t("actions.changeIconDetail") }),
      app.customIcon ? menuItem(t("actions.resetIcon"), onResetIcon) : null,
      menuItem(t("actions.sleepAfter"), onSleepAfter, { detail: t("sleep.summary", { secs: app.hibernateAfterSecs }) }),
      menuItem(t("actions.aiRead"), onAiRead, { detail: app.aiRead ? t("aiRead.on") : t("aiRead.off") }),
      isOpen(app.state) && memoryBytes ? infoItem(t("actions.memory"), formatBytes(memoryBytes)) : null,
      infoItem(t("actions.data"), sizesReady ? formatBytes(app.profileBytes) : t("storage.measuring")),
      menuItem(t("actions.delete"), onDelete, { danger: true }),
    ),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--primary", type: "button", onclick: onOpen }, isOpen(app.state) ? t("actions.showApp") : t("actions.openApp")),
    ),
  );
}
