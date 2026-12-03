import { t } from "../i18n/index.js";
import { formatBytes } from "../format.js";
import { isOpen } from "../app-state.js";

/** All the memory PWA Runtime uses now: the open apps, the engine they share and the hub. */
function totalMemory(memory) {
  if (!memory) return 0;
  return Object.values(memory.apps).reduce((sum, bytes) => sum + bytes, memory.shared);
}

export function renderSummary(node, apps, memory) {
  const open = apps.filter((app) => isOpen(app.state)).length;
  const counts = open
    ? t("page.summary.using", { total: apps.length, open })
    : t("page.summary.installed", { total: apps.length });
  const bytes = open ? totalMemory(memory) : 0;
  node.textContent = bytes ? `${counts} · ${t("page.summary.memory", { size: formatBytes(bytes) })}` : counts;
}
