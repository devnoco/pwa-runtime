const apps = (count) => (count === 1 ? "1 app" : `${count} apps`);
const appGroup = ({ name, others }) => (others ? `${name} and ${apps(others)}` : name);
const isPlural = ({ others }) => Boolean(others);

export default {
  "document.title": "PWA Runtime Manager",
  "page.title": "Installed apps",
  "page.summary.using": ({ total, open }) => `${open} of ${apps(total)} in use`,
  "page.summary.installed": ({ total }) => `${apps(total)} installed`,
  "page.summary.memory": ({ size }) => `${size} of memory`,
  "list.label": "App list",

  "state.active": "Running",
  "state.idle": "Minimized",
  "state.hibernating": "Sleeping",
  "state.hibernated": "Sleeping",
  "state.closing": "Closing",

  "app.open": "Open",
  "app.show": "Show",
  "app.more": "More",
  "app.moreLabel": ({ name }) => `More options for ${name}`,
  "app.manageLabel": ({ name }) => `Manage ${name}`,
  "app.updateBadge": "Update",

  "actions.update": "Update",
  "actions.updateDetail": ({ name, icon }) =>
    name && icon ? "New name and icon" : name ? "New name" : "New icon",
  "actions.rename": "Rename",
  "actions.resetName": "Use the site's name",
  "actions.changeIcon": "Change icon",
  "actions.changeIconDetail": "PNG, JPG, ICO and more",
  "actions.resetIcon": "Use the site's icon",
  "actions.sleepAfter": "Sleep after",
  "actions.memory": "Memory",
  "actions.data": "Data",
  "actions.delete": "Delete",
  "actions.openApp": "Open app",
  "actions.showApp": "Show app",

  "delete.title": ({ name }) => `Delete ${name}?`,
  "delete.desc": "If you delete its data, you'll need to sign in again.",
  "delete.purge": "Also delete saved data",
  "update.title": "Here's what changes",
  "update.desc": ({ name, icon }) =>
    `The app sent ${name && icon ? "a new name and icon" : name ? "a new name" : "a new icon"}. Its address stays the same.`,
  "update.now": "Now",
  "update.next": "After",
  "update.confirm": "Update",

  "common.cancel": "Cancel",
  "common.save": "Save",
  "rename.title": "Rename",
  "rename.desc": "The Start menu and desktop shortcuts are renamed too.",
  "rename.label": "App name",
  "sleep.title": "Sleep after minimizing",
  "sleep.desc": "A sleeping app frees its memory and loads its page again when you open it. Apps playing sound, in a call or downloading stay awake.",
  "sleep.current": "Current",
  "sleep.delay": ({ secs }) => {
    const [n, unit] = secs % 3600 === 0 ? [secs / 3600, "hour"] : secs % 60 === 0 ? [secs / 60, "minute"] : [secs, "second"];
    return `${n} ${unit}${n === 1 ? "" : "s"}`;
  },
  "sleep.choice": ({ secs }, tr) => (secs === 0 ? "Never" : tr("sleep.delay", { secs })),
  "sleep.summary": ({ secs }, tr) => (secs === 0 ? "Never" : tr("sleep.delay", { secs })),
  "common.delete": "Delete",

  "damaged.title": ({ count }) => `${count} app ${count === 1 ? "registration is" : "registrations are"} damaged`,
  "damaged.desc": ({ ids }) => `${ids} · The app data is untouched. Reinstall with the command below to repair it`,
  "memory.title": (group) =>
    `Minimized ${appGroup(group)} ${isPlural(group) ? "are" : "is"} still using memory`,
  "memory.desc": "It will reload from the start when you open it again",
  "memory.release": "Free memory",

  "runtime.title": "A new version of PWA Runtime is out",
  "runtime.versions": ({ current, next }) => `You have ${current}. New: ${next}`,
  "runtime.update": "Update",
  "runtime.installing": "Downloading",
  "runtime.installedTitle": ({ version }) => `Version ${version} is ready`,
  "runtime.installedDesc": "Close all apps and the manager, then open them again to use it",
  "runtime.failedTitle": "Couldn't update",
  "runtime.failedDesc": "Try again in a moment",
  "runtime.retry": "Try again",

  "storage.title": "Storage",
  "storage.totalLabel": ({ size }) => `Total ${size}`,
  "storage.cleanable": ({ size }) => `${size} can be cleared`,
  "storage.cleanup": "Clean up",
  "storage.measuring": "Calculating size…",

  "cleanup.title": "Clean up storage",
  "cleanup.desc": "Your sign-ins and app data stay as they are.",
  "cleanup.cache": "Cache",
  "cleanup.cacheHint": "Apps download it again when they open",
  "cleanup.cacheHintRunning": "Available after you close all apps",
  "cleanup.confirm": ({ size }) => `Clear ${size}`,
  "cleanup.confirmEmpty": "Clear",

  "empty.title": "No apps installed yet",
  "empty.desc": "Install one from the browser extension",

  "toast.deleted": ({ name }) => `Deleted ${name}`,
  "toast.freed": ({ size }) => `Cleared ${size}`,
  "toast.memoryReleased": "Memory freed",
  "toast.renamed": ({ name }) => `Renamed to ${name}`,
  "toast.nameReset": ({ name }) => `Back to the site's name, ${name}`,
  "toast.iconChanged": ({ name }) => `Changed the icon of ${name}`,
  "toast.sleepAfterSet": ({ name, secs, delay }) =>
    secs === 0 ? `${name} no longer sleeps` : `${name} sleeps ${delay} after minimizing`,
  "toast.iconReset": ({ name }) => `${name} uses the site's icon again`,
  "toast.updated": ({ name }) => `Updated ${name}`,

  "error.engine_running": "Close all apps and try again",
  "error.app_open": "Close the app first",
  "error.not_installed": "This app isn't installed",
  "error.nothing_selected": "Choose something to clear",
  "error.no_update": "No updates",
  "error.bad_sleep_after": "Choose a delay from 5 seconds to 24 hours, or never",
  "error.bad_name": "Enter a name of 1 to 80 characters",
  "error.bad_icon_image": "This file can't be used as an icon. Choose a PNG, JPG, ICO, BMP or WebP image up to 20 MB",
  "error.old_data_in_use": "Data from this app's earlier install is still in use. Close all apps and install again",
};
