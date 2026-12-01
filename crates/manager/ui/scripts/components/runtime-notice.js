import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";

function content({ version, available, progress }) {
  switch (progress.phase) {
    case "installing":
      return { title: t("runtime.title"), desc: t("runtime.installing") };
    case "installed":
      return { title: t("runtime.installedTitle", { version: progress.version }), desc: t("runtime.installedDesc") };
    case "failed":
      return { title: t("runtime.failedTitle"), desc: t("runtime.failedDesc"), action: t("runtime.retry") };
    default:
      return available
        ? { title: t("runtime.title"), desc: t("runtime.versions", { current: version, next: available }), action: t("runtime.update") }
        : null;
  }
}

export function renderRuntimeNotice(container, runtime, { onUpdate }) {
  const view = content(runtime);
  container.hidden = !view;
  if (!view) return;

  mount(
    container,
    h(
      "div",
      { class: "notice__text" },
      h("p", { class: "notice__title" }, view.title),
      h("p", { class: "notice__desc" }, view.desc),
    ),
    view.action
      ? h("button", { class: "btn btn--small btn--primary", type: "button", onclick: (event) => onUpdate(event.currentTarget) }, view.action)
      : null,
  );
}
