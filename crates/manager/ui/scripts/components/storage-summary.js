import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";
import { formatBytes } from "../format.js";
import { appColors } from "../series-colors.js";

/** One entry per app with data, largest first, each in its icon's color. */
function entries(apps, iconColors) {
  const colors = appColors(apps, iconColors);
  return apps
    .filter((app) => app.profileBytes > 0)
    .map((app) => ({ label: app.name, bytes: app.profileBytes, color: colors.get(app.id) }))
    .sort((a, b) => b.bytes - a.bytes);
}

function colored(tag, className, { color, gray }) {
  if (gray !== undefined) {
    const node = h(tag, { class: `${className} app-color--gray` });
    node.style.setProperty("--gray", String(gray));
    return node;
  }
  const node = h(tag, { class: `${className} app-color` });
  node.style.setProperty("--app", color);
  return node;
}

function cleanupRow({ cacheBytes }, onCleanup) {
  const bytes = cacheBytes;
  if (!bytes) return null;
  return h(
    "div",
    { class: "storage__cleanup" },
    h("span", { class: "storage__label" }, t("storage.cleanable", { size: formatBytes(bytes) })),
    h("button", { class: "btn btn--small btn--weak", type: "button", onclick: onCleanup }, t("storage.cleanup")),
  );
}

export function renderStorage(container, { apps, iconColors = {}, cleanable, sizesReady }, { onCleanup }) {
  // Sizes are measured in the background; until then, say so instead of showing zeros.
  if (!sizesReady) {
    container.parentElement.hidden = apps.length === 0;
    mount(container, h("p", { class: "storage__label" }, t("storage.measuring")));
    return;
  }
  const items = entries(apps, iconColors);
  const total = items.reduce((sum, item) => sum + item.bytes, 0);
  container.parentElement.hidden = total === 0;
  if (!total) return;

  const segments = items.map((item) => {
    const node = colored("span", "storage__segment", item.color);
    node.style.width = `${(item.bytes / total) * 100}%`;
    node.title = `${item.label} · ${formatBytes(item.bytes)}`;
    return node;
  });

  mount(
    container,
    h("p", { class: "storage__total" }, formatBytes(total)),
    h("div", { class: "storage__bar", role: "img", "aria-label": t("storage.totalLabel", { size: formatBytes(total) }) }, ...segments),
    h(
      "ul",
      { class: "storage__rows" },
      ...items.map((item) =>
        h(
          "li",
          {},
          colored("span", "storage__dot", item.color),
          h("span", { class: "storage__label" }, item.label),
          h("span", { class: "storage__size" }, formatBytes(item.bytes)),
        ),
      ),
    ),
    cleanupRow(cleanable, onCleanup),
  );
}
