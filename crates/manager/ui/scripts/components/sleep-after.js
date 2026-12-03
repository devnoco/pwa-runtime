import { t } from "../i18n/index.js";
import { h } from "../dom.js";

/** Delays offered, in seconds. 0 keeps the app awake. */
const CHOICES = [30, 60, 300, 900, 3600, 0];

/** Every choice, plus the current delay when it was set to something else (with the CLI). */
function choicesWith(current) {
  if (CHOICES.includes(current)) return CHOICES;
  const timed = [...CHOICES.filter((s) => s > 0), current].sort((a, b) => a - b);
  return [...timed, 0];
}

/** A sheet to pick how long an app waits after it is minimized before it sleeps. */
export function sleepAfterForm(app, { onCancel, onPick }) {
  const current = app.hibernateAfterSecs;
  const items = choicesWith(current).map((secs) =>
    h(
      "button",
      {
        class: `sheet-menu__item${secs === current ? " sheet-menu__item--current" : ""}`,
        type: "button",
        "aria-pressed": String(secs === current),
        onclick: (event) => (secs === current ? onCancel() : onPick(secs, event.currentTarget)),
      },
      h("span", {}, t("sleep.choice", { secs })),
      secs === current ? h("small", {}, t("sleep.current")) : null,
    ),
  );
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("sleep.title")),
    h("p", { class: "sheet__desc" }, t("sleep.desc")),
    h("div", { class: "sheet-menu" }, ...items),
  );
}
