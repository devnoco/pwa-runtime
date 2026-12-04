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
import { removeFromStorage, renderStorage } from "./components/storage-summary.js";
import { vanish } from "./vanish.js";
import { renderEmptyState } from "./components/empty-state.js";
import { openSheet } from "./components/sheet.js";
import { appActions, nameIconMenu } from "./components/app-actions.js";
import { deleteConfirm } from "./components/delete-confirm.js";
import { renameForm } from "./components/rename-form.js";
import { sleepAfterForm } from "./components/sleep-after.js";
import { dataLocationForm, dataMoveConfirm } from "./components/data-location.js";
import { updateConfirm } from "./components/update-confirm.js";
import { cleanupOptions } from "./components/cleanup-options.js";
import { closeAllConfirm } from "./components/close-all.js";
import { aiAccessConfirm, aiAccessForm } from "./components/ai-access.js";
import { isOpen } from "./app-state.js";

const REFRESH_MS = 2000;

const view = {
  summary: document.getElementById("summary"),
  closeAll: document.getElementById("close-all"),
  list: document.getElementById("app-list"),
  memory: document.getElementById("memory-notice"),
  damaged: document.getElementById("damaged-notice"),
  runtime: document.getElementById("runtime-notice"),
  storage: document.getElementById("storage"),
};
const toast = createToast();
let latest = null;
let lastSnapshot = "";
// While a deleted app is leaving, a refresh would remove it at once; it waits until the motion ends.
let leaving = false;

/** Deletes an app and lets it leave the list and the storage chart before the view is refreshed. */
async function uninstall(app, purge) {
  leaving = true;
  try {
    const reply = await request("uninstall", { appId: app.id, purge });
    toast(reply.ok ? t("toast.deleted", { name: app.name }) : errorText(reply));
    if (reply.ok) {
      const row = [...view.list.querySelectorAll(".app-row")].find((node) => node.dataset.appId === app.id);
      await vanish([row, removeFromStorage(view.storage, app.id)]);
    }
  } finally {
    leaving = false;
  }
  refresh();
}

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
          sheet.close();
          await uninstall(app, purge);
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

  const renamed = (reply, done) => {
    toast(reply.ok ? t(done, { name: reply.name }) : errorText(reply));
    if (reply.ok) sheet.close();
    refresh();
  };

  const rename = () =>
    sheet.show(
      renameForm(app, {
        onCancel: sheet.close,
        onConfirm: (name, button) =>
          withBusy(button, async () => renamed(await request("rename", { appId: app.id, name }), "toast.renamed")),
      }),
    );

  const resetName = (event) =>
    withBusy(event.currentTarget, async () => renamed(await request("resetName", { appId: app.id }), "toast.nameReset"));

  const sleepAfter = () =>
    sheet.show(
      sleepAfterForm(app, {
        onCancel: sheet.close,
        onPick: (secs, button) =>
          withBusy(button, async () => {
            const reply = await request("setSleepAfter", { appId: app.id, secs });
            if (reply.ok) sheet.close();
            toast(reply.ok ? t("toast.sleepAfterSet", { name: app.name, secs, delay: t("sleep.delay", { secs }) }) : errorText(reply));
            refresh();
          }),
      }),
    );

  const setAiAccess = (level) => (button) =>
    withBusy(button, async () => {
      const reply = await request("setAiAccess", { appId: app.id, level });
      if (reply.ok) sheet.close();
      toast(reply.ok ? t(`toast.aiAccess.${level}`, { name: app.name }) : errorText(reply));
      refresh();
    });

  // Turning AI access down needs no question; turning it up says what the assistant will see or do.
  const aiAccess = () =>
    sheet.show(
      aiAccessForm(app, {
        onCancel: showActions,
        onPick: (level, button) =>
          level === "off"
            ? setAiAccess(level)(button)
            : sheet.show(aiAccessConfirm(app, level, { onBack: aiAccess, onConfirm: setAiAccess(level) })),
      }),
    );
  const nameIcon = () =>
    sheet.show(
      nameIconMenu(app, {
        onRename: rename,
        onResetName: resetName,
        onChangeIcon: setIcon("pickIcon", "toast.iconChanged"),
        onResetIcon: setIcon("resetIcon", "toast.iconReset"),
        onBack: showActions,
      }),
    );

  function showActions() {
    sheet.show(
      appActions(app, latest.icons[app.id], {
        onOpen: () => {
          sheet.close();
          openApp(app);
        },
        onUpdate: confirmUpdate,
        onNameIcon: nameIcon,
        onSleepAfter: sleepAfter,
        onAiAccess: aiAccess,
        onDelete: confirmDelete,
      }, { sizesReady: latest.sizesReady, memoryBytes: latest.memory?.apps[app.id] }),
    );
  }

  showActions();
}

/** Closes every open app after asking; the manager stays open. */
function closeAllApps() {
  const count = latest.apps.filter((app) => isOpen(app.state)).length;
  const sheet = openSheet(t("closeAll.button"));
  sheet.show(
    closeAllConfirm(count, {
      onCancel: sheet.close,
      onConfirm: (button) =>
        withBusy(button, async () => {
          const reply = await request("closeApps");
          sheet.close();
          toast(reply.ok ? t("toast.appsClosed") : errorText(reply));
          refresh();
        }),
    }),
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

/** Moves app data to another folder: pick it, see what happens, then hand over to the helper. */
function moveData() {
  const sheet = openSheet(t("dataMove.title"));
  const confirm = (plan) =>
    sheet.show(
      dataMoveConfirm(plan, {
        onBack: show,
        onConfirm: (button) =>
          withBusy(button, async () => {
            const reply = await request("moveData", { folder: plan.folder });
            // On success every window closes now; the helper reopens the manager when the move is done.
            if (!reply.ok) toast(errorText(reply));
          }),
      }),
    );
  const preview = (cmd) => (button) =>
    withBusy(button, async () => {
      const reply = await request(cmd);
      if (reply.cancelled) return;
      if (!reply.ok) return toast(errorText(reply));
      confirm(reply);
    });
  const show = () =>
    sheet.show(
      dataLocationForm(latest.dataLocation, {
        onPick: preview("pickDataFolder"),
        onDefault: preview("checkDataDefault"),
        onCancel: sheet.close,
      }),
    );
  show();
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
  renderSummary(view.summary, overview.apps, overview.memory);
  view.closeAll.hidden = !overview.apps.some((app) => isOpen(app.state));
  if (overview.apps.length) renderAppList(view.list, overview, { onOpen: openApp, onSelect: manage });
  else renderEmptyState(view.list);
  renderDamagedNotice(view.damaged, overview.damaged);
  renderMemoryNotice(view.memory, overview.apps, { onRelease: releaseMemory });
  renderRuntimeNotice(view.runtime, overview.runtime, { onUpdate: updateRuntime });
  renderStorage(view.storage, overview, { onCleanup: cleanUp, onMoveData: moveData });
}

// While sizes are being measured, ask more often so apps show up as soon as each one is measured.
const MEASURING_REFRESH_MS = 300;
let measuringPoll;

async function refresh() {
  if (leaving) return;
  const reply = await request("overview");
  if (leaving) return;
  if (!reply.ok) return toast(errorText(reply));
  clearTimeout(measuringPoll);
  if (!reply.data.sizesReady && !document.hidden) measuringPoll = setTimeout(refresh, MEASURING_REFRESH_MS);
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
  if (document.hidden) {
    clearInterval(poll);
    clearTimeout(measuringPoll);
  } else {
    startPolling();
  }
});

applyStaticText();
view.closeAll.addEventListener("click", closeAllApps);
startPolling();
