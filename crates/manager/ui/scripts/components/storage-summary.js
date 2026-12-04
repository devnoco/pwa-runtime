import { t } from "../i18n/index.js";
import { h, mount } from "../dom.js";
import { formatBytes } from "../format.js";
import { appColors } from "../series-colors.js";

// Must match the transition in storage.css.
const GROW_MS = 600;
// Apps whose sizes arrive together appear one after another, largest first, this far apart.
const STAGGER_MS = 150;

// What the chart last showed, so a change moves on from there: the total, and each app's share (%)
// and size. An app not in it yet comes in: its row rises in and its segment grows from nothing.
const nothingShown = () => ({ total: 0, shares: new Map(), bytes: new Map() });
let shown = nothingShown();

const animated = () => !matchMedia("(prefers-reduced-motion: reduce)").matches;

/** One entry per measured app with data, largest first, each in its icon's color. */
function entries(apps, iconColors, measured) {
  const colors = appColors(apps, iconColors);
  return apps
    .filter((app) => measured.has(app.id) && app.profileBytes > 0)
    .map((app) => ({ id: app.id, label: app.name, bytes: app.profileBytes, color: colors.get(app.id) }))
    .sort((a, b) => b.bytes - a.bytes);
}

/** Counts the bytes shown in `node` from `from` to `to`, slowing down at the end like --ease. */
function countUp(node, from, to, { delay = 0, duration = GROW_MS } = {}) {
  if (!animated() || from === to) {
    node.textContent = formatBytes(to);
    return;
  }
  node.textContent = formatBytes(from);
  const start = performance.now() + delay;
  const step = (now) => {
    const progress = Math.min(1, Math.max(0, (now - start) / duration));
    const eased = 1 - (1 - progress) ** 4;
    node.textContent = formatBytes(Math.round(from + (to - from) * eased));
    if (progress < 1 && node.isConnected) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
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

/** Where app data is kept, with a way to move it to another drive. */
function locationRow(location, onMoveData) {
  if (!location) return null;
  return h(
    "div",
    { class: "storage__cleanup storage__location" },
    h(
      "span",
      { class: "storage__label" },
      t("storage.location"),
      h("span", { class: "storage__path", title: location.path }, location.path),
    ),
    h("button", { class: "btn btn--small btn--weak", type: "button", onclick: onMoveData }, t("storage.locationChange")),
  );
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

/**
 * Starts taking a deleted app out of the chart: the other segments widen to their new shares while its
 * own narrows to nothing, and the total counts down. Returns the app's row, for the caller to vanish.
 * The next render then carries on from there instead of starting over.
 */
export function removeFromStorage(container, id) {
  const bytes = shown.bytes.get(id);
  if (bytes === undefined) return null;
  const total = shown.total - bytes;
  shown.bytes.delete(id);
  const shares = new Map([...shown.bytes].map(([other, b]) => [other, total ? (b / total) * 100 : 0]));
  for (const segment of container.querySelectorAll(".storage__segment")) {
    segment.style.transitionDelay = "0ms";
    segment.style.width = `${shares.get(segment.dataset.appId) ?? 0}%`;
  }
  const totalNode = container.querySelector(".storage__total");
  if (totalNode) countUp(totalNode, shown.total, total);
  shown = { total, shares, bytes: shown.bytes };
  return [...container.querySelectorAll(".storage__rows li")].find((row) => row.dataset.appId === id) ?? null;
}

/** The total, with a spinner beside it while sizes are still being measured. */
function totalLine(totalNode, measuring) {
  return h(
    "div",
    { class: "storage__head" },
    totalNode,
    measuring ? h("span", { class: "storage__spinner", role: "status", "aria-label": t("storage.measuring") }) : null,
  );
}

export function renderStorage(
  container,
  { apps, iconColors = {}, cleanable, sizesReady, measuredApps = [], dataLocation },
  { onCleanup, onMoveData },
) {
  // Sizes are measured in the background, app by app. Measured apps show up as they come; until the
  // first one, an empty bar waits for them.
  const measuring = !sizesReady;
  const items = entries(apps, iconColors, new Set(measuredApps));
  const total = items.reduce((sum, item) => sum + item.bytes, 0);
  container.parentElement.hidden = measuring ? apps.length === 0 : total === 0;
  if (!total) {
    shown = nothingShown();
    if (!measuring) return;
    mount(
      container,
      totalLine(h("p", { class: "storage__total storage__total--pending" }, formatBytes(0)), true),
      h("div", { class: "storage__bar storage__bar--pending", role: "img", "aria-label": t("storage.measuring") }),
    );
    return;
  }

  // Apps that weren't shown yet come in one after another; the others move on from what they showed.
  let arriving = 0;
  const delays = new Map(items.map((item) => [item.id, shown.bytes.has(item.id) ? 0 : arriving++ * STAGGER_MS]));
  const shares = new Map(items.map((item) => [item.id, (item.bytes / total) * 100]));

  const segments = items.map((item) => {
    const node = colored("span", "storage__segment", item.color);
    node.dataset.appId = item.id;
    node.style.width = `${shown.shares.get(item.id) ?? 0}%`;
    node.style.transitionDelay = `${delays.get(item.id)}ms`;
    node.title = `${item.label} · ${formatBytes(item.bytes)}`;
    return node;
  });

  const rows = items.map((item) => {
    const isNew = !shown.bytes.has(item.id);
    const size = h("span", { class: "storage__size" });
    countUp(size, shown.bytes.get(item.id) ?? 0, item.bytes, { delay: delays.get(item.id) });
    const row = h(
      "li",
      { class: isNew ? "storage__row--enter" : null },
      colored("span", "storage__dot", item.color),
      h("span", { class: "storage__label" }, item.label),
      size,
    );
    row.dataset.appId = item.id;
    row.style.animationDelay = `${delays.get(item.id)}ms`;
    return row;
  });

  const totalNode = h("p", { class: "storage__total" });
  countUp(totalNode, shown.total, total, { duration: GROW_MS + Math.max(0, arriving - 1) * STAGGER_MS });
  shown = { total, shares, bytes: new Map(items.map((item) => [item.id, item.bytes])) };

  mount(
    container,
    totalLine(totalNode, measuring),
    h("div", { class: "storage__bar", role: "img", "aria-label": t("storage.totalLabel", { size: formatBytes(total) }) }, ...segments),
    h("ul", { class: "storage__rows" }, ...rows),
    measuring ? null : cleanupRow(cleanable, onCleanup),
    measuring ? null : locationRow(dataLocation, onMoveData),
  );
  // Lay out the starting widths first, so the change to the new ones is animated.
  void container.offsetWidth;
  items.forEach((item, i) => {
    segments[i].style.width = `${shares.get(item.id)}%`;
  });
}
