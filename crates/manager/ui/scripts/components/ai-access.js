import { t } from "../i18n/index.js";
import { h } from "../dom.js";

/** What AI assistants may do with an app, least first. */
export const LEVELS = ["off", "read", "control"];

/** The app's current level, from its two settings. */
export function aiLevel(app) {
  if (app.aiControl) return "control";
  return app.aiRead ? "read" : "off";
}

/** A sheet to pick what AI assistants connected through MCP may do with this app. */
export function aiAccessForm(app, { onCancel, onPick }) {
  const current = aiLevel(app);
  const items = LEVELS.map((level) =>
    h(
      "button",
      {
        class: `sheet-menu__item${level === current ? " sheet-menu__item--current" : ""}`,
        type: "button",
        "aria-pressed": String(level === current),
        onclick: (event) => (level === current ? onCancel() : onPick(level, event.currentTarget)),
      },
      h("span", {}, t(`aiAccess.${level}`)),
      level === current ? h("small", {}, t("sleep.current")) : t(`aiAccess.${level}Detail`) ? h("small", {}, t(`aiAccess.${level}Detail`)) : null,
    ),
  );
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("aiAccess.title")),
    h("p", { class: "sheet__desc" }, t("aiAccess.desc")),
    h("div", { class: "sheet-menu" }, ...items),
  );
}

/** Asks before a level that shows the page to an assistant, or lets it act as the user. */
export function aiAccessConfirm(app, level, { onBack, onConfirm }) {
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t(`aiAccess.${level}ConfirmTitle`, { name: app.name })),
    h("p", { class: "sheet__desc" }, t(`aiAccess.${level}ConfirmDesc`)),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onBack }, t("common.back")),
      h(
        "button",
        { class: `btn btn--large ${level === "control" ? "btn--danger" : "btn--primary"}`, type: "button", onclick: (e) => onConfirm(e.currentTarget) },
        t("aiAccess.allow"),
      ),
    ),
  );
}
