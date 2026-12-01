import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";

export function renderMemoryNotice(container, apps, { onRelease }) {
  const idleApps = apps.filter((app) => app.state === "idle");
  container.hidden = idleApps.length === 0;
  if (!idleApps.length) return;

  mount(
    container,
    h(
      "div",
      { class: "notice__text" },
      h("p", { class: "notice__title" }, t("memory.title", { name: idleApps[0].name, others: idleApps.length - 1 })),
      h("p", { class: "notice__desc" }, t("memory.desc")),
    ),
    h(
      "button",
      { class: "btn btn--small btn--primary", type: "button", onclick: (event) => onRelease(event.currentTarget) },
      t("memory.release"),
    ),
  );
}
