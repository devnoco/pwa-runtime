import { HostUnavailableError, expectOk } from "./host.js";
import { activeTab, inspectPage } from "./page.js";
import { isInstallable, parseUrl, withoutQuery } from "./url.js";
import { setBusy, showActions, showMessage, showSite } from "./view.js";
import { applyStaticText, t } from "./i18n.js";
import { createCheckbox } from "./checkbox.js";
import { prefersDesktopShortcut, rememberDesktopShortcut } from "./preferences.js";

function showError(error) {
  if (error instanceof HostUnavailableError) {
    showMessage(t("hostMissing"), { tone: "error", code: "pwa-runtime setup" });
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
  if (!page.manifest) return showMessage(t("notPwa"));

  const pageUrl = withoutQuery(url);
  const status = await expectOk({ type: "status", url: pageUrl });
  if (!status.installable) return showMessage(t("notInstallable"));
  if (status.installed) return offerLaunch(status.appId, t("isInstalled"));
  offerInstall(pageUrl);
}

async function openManager() {
  await expectOk({ type: "manager" });
  window.close();
}

applyStaticText();
document.getElementById("manage").addEventListener("click", () => run(openManager));
main().catch(showError);
