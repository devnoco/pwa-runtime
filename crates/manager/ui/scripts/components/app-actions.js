import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { formatBytes, hostOf } from "../format.js";
import { isOpen } from "../app-state.js";
import { appIcon } from "./app-icon.js";
import { aiLevel } from "./ai-access.js";

function menuItem(label, onClick, { detail, danger } = {}) {
  return h(
    "button",
    { class: `sheet-menu__item${danger ? " sheet-menu__item--danger" : ""}`, type: "button", onclick: onClick },
    h("span", {}, label),
    detail ? h("small", {}, detail) : null,
  );
}

/** Memory (while open) and data size, under the app's address. */
function usageLine(app, { sizesReady, memoryBytes }) {
  const parts = [];
  if (isOpen(app.state) && memoryBytes) parts.push(t("actions.memoryShort", { size: formatBytes(memoryBytes) }));
  parts.push(sizesReady ? t("actions.dataShort", { size: formatBytes(app.profileBytes) }) : t("storage.measuring"));
  return h("p", { class: "sheet__desc sheet-app__usage" }, parts.join(" · "));
}

export function appActions(
  app,
  icon,
  { onOpen, onUpdate, onNameIcon, onSleepAfter, onAiAccess, onDelete },
  { sizesReady = true, memoryBytes } = {},
) {
  return h(
    "div",
    {},
    h(
      "div",
      { class: "sheet-app" },
      appIcon(icon),
      h(
        "div",
        {},
        h("h2", { class: "sheet__title" }, app.name),
        h("p", { class: "sheet__desc" }, hostOf(app.origin)),
        usageLine(app, { sizesReady, memoryBytes }),
      ),
    ),
    h(
      "div",
      { class: "sheet-menu" },
      app.update ? menuItem(t("actions.update"), onUpdate, { detail: t("actions.updateDetail", app.update) }) : null,
      menuItem(t("actions.nameIcon"), onNameIcon, { detail: "›" }),
      menuItem(t("actions.sleepAfter"), onSleepAfter, { detail: t("sleep.summary", { secs: app.hibernateAfterSecs }) }),
      menuItem(t("actions.aiAccess"), onAiAccess, { detail: t(`aiAccess.${aiLevel(app)}`) }),
      menuItem(t("actions.delete"), onDelete, { danger: true }),
    ),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--primary", type: "button", onclick: onOpen }, isOpen(app.state) ? t("actions.showApp") : t("actions.openApp")),
    ),
  );
}

/** The second step of "Name and icon": change either, or go back to the site's. */
export function nameIconMenu(app, { onRename, onResetName, onChangeIcon, onResetIcon, onBack }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("actions.nameIcon")),
    h(
      "div",
      { class: "sheet-menu" },
      menuItem(t("actions.rename"), onRename, { detail: app.name }),
      app.customName ? menuItem(t("actions.resetName"), onResetName) : null,
      menuItem(t("actions.changeIcon"), onChangeIcon, { detail: t("actions.changeIconDetail") }),
      app.customIcon ? menuItem(t("actions.resetIcon"), onResetIcon) : null,
    ),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onBack }, t("common.back")),
    ),
  );
}