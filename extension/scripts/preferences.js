const DESKTOP_SHORTCUT = "desktopShortcut";

export const prefersDesktopShortcut = () => localStorage.getItem(DESKTOP_SHORTCUT) === "true";

export function rememberDesktopShortcut(on) {
  localStorage.setItem(DESKTOP_SHORTCUT, String(on));
}
