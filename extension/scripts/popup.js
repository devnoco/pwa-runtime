import { HostUnavailableError, expectOk } from "./host.js";
import { activeTab, inspectPage } from "./page.js";
import { isInstallable, parseUrl, withoutQuery } from "./url.js";
import { setBusy, showActions, showMessage, showSite } from "./view.js";
import { applyStaticText, t } from "./i18n.js";
import { createCheckbox } from "./checkbox.js";
import { prefersDesktopShortcut, rememberDesktopShortcut } from "./preferences.js";

const RUNTIME_DOWNLOAD = "https://github.com/devnoco/pwa-runtime/releases/latest";

function showError(error) {
  if (error instanceof HostUnavailableError) {
    // Usually the extension came from a store and PWA Runtime isn't on this PC yet: say where to get it.
    showActions(t("hostMissing"), [
      { label: t("downloadRuntime"), onClick: () => chrome.tabs.create({ url: RUNTIME_DOWNLOAD }) },
    ]);
  } else {
    showMessage(error.message, { tone: "error" });
  }
}

async function run(task) {
  setBusy(true);
  try {
    await task();
  } catch (error) {
    showError(error);
  }
}

function offerLaunch(appId, text) {
  showActions(text, [{ label: t("open"), onClick: () => run(() => launch(appId)) }], { tone: "ok" });
}

async function launch(appId) {
  await expectOk({ type: "launch", appId });
  window.close();
}

async function install(url, desktop) {
  showMessage(t("approveInDialog"));
  const reply = await expectOk({ type: "install", url, desktop });
  if (reply.result === "cancelled") {
    offerInstall(url, t("cancelled"));
    return;
  }
  offerLaunch(reply.appId, reply.result === "installed" ? t("installed") : t("alreadyInstalled"));
}

function offerInstall(url, text) {
  const desktop = createCheckbox({
    label: t("desktopShortcut"),
    checked: prefersDesktopShortcut(),
    onChange: rememberDesktopShortcut,
  });
  showActions(text, [{ label: t("installAsApp"), onClick: () => run(() => install(url, desktop.isChecked())) }], {
    option: desktop.node,
  });
}

async function main() {
  const tab = await activeTab();
  const url = tab?.url ? parseUrl(tab.url) : null;
  if (!url) return showMessage(t("tabUnavailable"), { tone: "error" });

  showSite({ title: tab.title, origin: url.host, icon: tab.favIconUrl });
  if (!isInstallable(url)) return showMessage(t("httpsOnly"));

  const page = await inspectPage(tab.id);
  showSite({ title: page.title || tab.title, origin: url.host, icon: tab.favIconUrl ?? page.icon });

  const pageUrl = withoutQuery(url);
  const status = await expectOk({ type: "status", url: pageUrl });
  if (!status.installable) return showMessage(t("notInstallable"));
  if (status.installed) return offerLaunch(status.appId, t("isInstalled"));
  if (page.manifest) return offerInstall(pageUrl);
  // Runtimes before 0.2.0 install only pages with a manifest; they don't send `websites`.
  if (!status.websites) return showMessage(t("websiteNeedsUpdate"));
  offerInstall(pageUrl, t("installAsWebsite"));
}

async function openManager() {
  await expectOk({ type: "manager" });
  window.close();
}

applyStaticText();
document.getElementById("manage").addEventListener("click", () => run(openManager));
main().catch(showError);
