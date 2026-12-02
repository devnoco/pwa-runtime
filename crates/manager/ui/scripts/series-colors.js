// Colors of apps in the storage chart.
//
// Each app wears its icon's main color, so it can be recognized by color alone. Only the lightness is
// adjusted, in CSS for each theme (see .app-color in storage.css), so the color stays visible on the
// card. Apps whose icon has no color (black, white or gray) take the fixed colors --series-1 …
// --series-8 in install order, so they stay apart from each other and installing an app never
// repaints the others.

const FALLBACK_COUNT = 8;

/** Returns a Map from app ID to a CSS color. */
export function appColors(apps, iconColors) {
  const colors = new Map();
  let next = 0;
  const byInstall = [...apps].sort((a, b) => a.installedAt - b.installedAt || a.id.localeCompare(b.id));
  for (const app of byInstall) {
    const icon = iconColors[app.id];
    if (icon) {
      colors.set(app.id, icon);
    } else {
      colors.set(app.id, next < FALLBACK_COUNT ? `var(--series-${next + 1})` : "var(--series-other)");
      next += 1;
    }
  }
  return colors;
}
