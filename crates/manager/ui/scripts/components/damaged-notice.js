import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";

// Registrations whose app.json cannot be read. They are not in the app list, so say so and how to repair them.
export function renderDamagedNotice(container, damaged = []) {
  container.hidden = damaged.length === 0;
  if (!damaged.length) return;

  mount(
    container,
    h(
      "div",
      { class: "notice__text" },
      h("p", { class: "notice__title" }, t("damaged.title", { count: damaged.length })),
      h("p", { class: "notice__desc" }, t("damaged.desc", { ids: damaged.map((app) => app.id).join(", ") })),
      h("p", { class: "notice__desc" }, h("code", {}, "pwa-runtime install --url <URL> --app-id <ID> --replace")),
    ),
  );
}
