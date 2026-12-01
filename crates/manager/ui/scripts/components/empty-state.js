import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";

export function renderEmptyState(container) {
  mount(
    container,
    h(
      "div",
      { class: "empty" },
      h("p", { class: "empty__title" }, t("empty.title")),
      h("p", { class: "empty__desc" }, t("empty.desc")),
    ),
  );
}
