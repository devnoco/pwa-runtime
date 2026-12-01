import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";
import { formatBytes } from "../format.js";

function shade(index, count) {
  const strength = count <= 1 ? 100 : Math.round(100 - (index / count) * 65);
  return `color-mix(in srgb, var(--accent) ${strength}%, var(--surface-strong))`;
}

function entries(apps) {
  return apps
    .filter((app) => app.profileBytes > 0)
    .map((app, index, all) => ({ label: app.name, bytes: app.profileBytes, color: shade(index, all.length) }));
}

function colored(tag, className, color) {
  const node = h(tag, { class: className });
  node.style.background = color;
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

export function renderStorage(container, { apps, cleanable, sizesReady }, { onCleanup }) {
  // Sizes are measured in the background; until then, say so instead of showing zeros.
  if (!sizesReady) {
    container.parentElement.hidden = apps.length === 0;
    mount(container, h("p", { class: "storage__label" }, t("storage.measuring")));
    return;
  }
  const items = entries(apps);
  const total = items.reduce((sum, item) => sum + item.bytes, 0);
  container.parentElement.hidden = total === 0;
  if (!total) return;

  const segments = items.map((item) => {
    const node = colored("span", "storage__segment", item.color);
    node.style.width = `${(item.bytes / total) * 100}%`;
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
