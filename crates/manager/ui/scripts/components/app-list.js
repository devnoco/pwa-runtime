import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";
import { formatBytes, hostOf } from "../format.js";
import { badgeTone, isOpen, stateLabel } from "../app-state.js";
import { appIcon } from "./app-icon.js";
import { moreIcon } from "./icons.js";

function badge(state) {
  const label = stateLabel(state);
  return label ? h("span", { class: `badge badge--${badgeTone(state)}` }, label) : null;
}

function updateBadge(app) {
  return app.update ? h("span", { class: "badge badge--active" }, t("app.updateBadge")) : null;
}

function row(app, icon, memoryBytes, { onOpen, onSelect }) {
  const open = h(
    "button",
    {
      class: "btn btn--small btn--weak",
      type: "button",
      onclick: (event) => {
        event.stopPropagation();
        onOpen(app, event.currentTarget);
      },
    },
    isOpen(app.state) ? t("app.show") : t("app.open"),
  );
  const more = h(
    "button",
    {
      class: "icon-btn",
      type: "button",
      "aria-label": t("app.moreLabel", { name: app.name }),
      title: t("app.more"),
      onclick: (event) => {
        event.stopPropagation();
        onSelect(app);
      },
    },
    moreIcon(),
  );

  return h(
    "li",
    {
      class: "app-row",
      "data-app-id": app.id,
      tabindex: "0",
      role: "button",
      "aria-label": t("app.manageLabel", { name: app.name }),
      onclick: () => onSelect(app),
      onkeydown: (event) => {
        if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
          event.preventDefault();
          onSelect(app);
        }
      },
    },
    appIcon(icon),
    h(
      "div",
      { class: "app-row__text" },
      h("div", { class: "app-row__title" }, h("span", { class: "app-row__name" }, app.name), badge(app.state), updateBadge(app)),
      h("div", { class: "app-row__sub" }, subtitle(app, memoryBytes)),
    ),
    h("div", { class: "app-row__actions" }, open, more),
  );
}

/** The site, and for an open app the memory its own processes use now. */
function subtitle(app, memoryBytes) {
  const host = hostOf(app.origin);
  return isOpen(app.state) && memoryBytes ? `${host} · ${formatBytes(memoryBytes)}` : host;
}

export function renderAppList(container, { apps, icons, memory }, handlers) {
  mount(
    container,
    h("ul", { class: "app-list" }, ...apps.map((app) => row(app, icons[app.id], memory?.apps[app.id], handlers))),
  );
}
