import { t } from "../i18n/index.js";
import { isOpen } from "../app-state.js";

export function renderSummary(node, apps) {
  const open = apps.filter((app) => isOpen(app.state)).length;
  node.textContent = open
    ? t("page.summary.using", { total: apps.length, open })
    : t("page.summary.installed", { total: apps.length });
}
