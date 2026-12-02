import { request } from "./ipc.js";
import { withBusy } from "./dom.js";
import { formatBytes } from "./format.js";
import { applyStaticText, errorText, t } from "./i18n/index.js";
import { createToast } from "./components/toast.js";
import { renderSummary } from "./components/summary.js";
import { renderAppList } from "./components/app-list.js";
import { renderMemoryNotice } from "./components/memory-notice.js";
import { renderDamagedNotice } from "./components/damaged-notice.js";
import { renderRuntimeNotice } from "./components/runtime-notice.js";
import { renderStorage } from "./components/storage-summary.js";
import { renderEmptyState } from "./components/empty-state.js";
import { openSheet } from "./components/sheet.js";
import { appActions } from "./components/app-actions.js";
import { deleteConfirm } from "./components/delete-confirm.js";
import { updateConfirm } from "./components/update-confirm.js";
import { cleanupOptions } from "./components/cleanup-options.js";

const REFRESH_MS = 2000;

const view = {
  summary: document.getElementById("summary"),
  list: document.getElementById("app-list"),
  memory: document.getElementById("memory-notice"),
  damaged: document.getElementById("damaged-notice"),
  runtime: document.getElementById("runtime-notice"),
  storage: document.getElementById("storage"),
};
const toast = createToast();
let latest = null;
let lastSnapshot = "";

async function openApp(app, button) {
  const run = async () => {
    const reply = await request("open", { appId: app.id });
    if (!reply.ok) toast(errorText(reply));
  };
  return button ? withBusy(button, run) : run();
}

function manage(app) {
  const sheet = openSheet(t("app.manageLabel", { name: app.name }));

  const confirmDelete = () =>
    sheet.show(
      deleteConfirm(app, {
        onCancel: sheet.close,
        onConfirm: async ({ purge }) => {
          const reply = await request("uninstall", { appId: app.id, purge });
          sheet.close();
          toast(reply.ok ? t("toast.deleted", { name: app.name }) : errorText(reply));
          refresh();
        },
      }),
    );

  const confirmUpdate = () =>
    sheet.show(
      updateConfirm(
        app,
        { icon: latest.icons[app.id], nextIcon: latest.nextIcons[app.id] },
        {
          onCancel: sheet.close,
          onConfirm: async () => {
            const reply = await request("applyUpdate", { appId: app.id });
            sheet.close();
            toast(reply.ok ? t("toast.updated", { name: app.update.name ?? app.name }) : errorText(reply));
            refresh();
          },
        },
      ),
    );

  const setIcon = (cmd, done) => async (event) => {
    await withBusy(event.currentTarget, async () => {
      const reply = await request(cmd, { appId: app.id });
      if (reply.cancelled) return;
      sheet.close();
      toast(reply.ok ? t(done, { name: app.name }) : errorText(reply));
      refresh();
    });
  };

  sheet.show(
    appActions(app, latest.icons[app.id], {
      onOpen: () => {
        sheet.close();
        openApp(app);
      },
      onUpdate: confirmUpdate,
      onChangeIcon: setIcon("pickIcon", "toast.iconChanged"),
      onResetIcon: setIcon("resetIcon", "toast.iconReset"),
      onDelete: confirmDelete,
    }, { sizesReady: latest.sizesReady }),
  );
}

function releaseMemory(button) {
  return withBusy(button, async () => {
    const reply = await request("sleepIdle");
    toast(reply.ok ? t("toast.memoryReleased") : errorText(reply));
    refresh();
  });
}

function updateRuntime(button) {
  return withBusy(button, async () => {
    const reply = await request("updateRuntime");
    if (!reply.ok) toast(errorText(reply));
    refresh();
  });
}

function cleanUp() {
  const sheet = openSheet(t("cleanup.title"));
  sheet.show(
    cleanupOptions(
      { ...latest.cleanable, appsOpen: latest.appsOpen },
      {
        onCancel: sheet.close,
        onConfirm: async (selection) => {
          const reply = await request("cleanup", selection);
          sheet.close();
          const freed = reply.ok ? reply.freed.cacheBytes : 0;
          toast(reply.ok ? t("toast.freed", { size: formatBytes(freed) }) : errorText(reply));
          refresh();
        },
      },
    ),
  );
}

function render(overview) {
  latest = overview;
  renderSummary(view.summary, overview.apps);
  if (overview.apps.length) renderAppList(view.list, overview, { onOpen: openApp, onSelect: manage });
  else renderEmptyState(view.list);
  renderDamagedNotice(view.damaged, overview.damaged);
  renderMemoryNotice(view.memory, overview.apps, { onRelease: releaseMemory });
  renderRuntimeNotice(view.runtime, overview.runtime, { onUpdate: updateRuntime });
  renderStorage(view.storage, overview, { onCleanup: cleanUp });
}

async function refresh() {
  const reply = await request("overview");
  if (!reply.ok) return toast(errorText(reply));
  const snapshot = JSON.stringify(reply.data);
  if (snapshot === lastSnapshot) return;
  lastSnapshot = snapshot;
  render(reply.data);
}

let poll;

function startPolling() {
  clearInterval(poll);
  refresh();
  poll = setInterval(refresh, REFRESH_MS);
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden) clearInterval(poll);
  else startPolling();
});

applyStaticText();
startPolling();
