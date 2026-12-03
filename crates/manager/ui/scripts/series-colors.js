// Colors of apps in the storage chart.
//
// Each app wears its icon's main color, so it can be recognized by color alone. Only the lightness is
// adjusted, in CSS for each theme (see .app-color in storage.css), so the color stays visible on the
// card.
//
// A black-and-white icon comes as a gray (#vvvvvv) as light as its mix of white and black. One such app
// keeps that shade. Several are spread evenly over the gray range in that order, darkest icon darkest,
// because similar icons (a black mark on white) would otherwise get the same gray.
//
// Apps without an icon take the fixed colors --series-1 … --series-8 in install order, so they stay
// apart from each other and installing an app never repaints the others.

const FALLBACK_COUNT = 8;

/** Whether a color from an icon is a gray (#vvvvvv). */
export function isGray(color) {
  return /^#([0-9a-f]{2})\1\1$/i.test(color);
}

/**
 * Returns a Map from app ID to `{ color }` (a CSS color) or `{ gray }` (0 darkest … 1 lightest,
 * see .app-color--gray).
 */
export function appColors(apps, iconColors) {
  const colors = new Map();
  let next = 0;
  const grays = [];
  const byInstall = [...apps].sort((a, b) => a.installedAt - b.installedAt || a.id.localeCompare(b.id));
  for (const app of byInstall) {
    const icon = iconColors[app.id];
    if (icon && isGray(icon)) {
      grays.push({ id: app.id, level: parseInt(icon.slice(1, 3), 16) / 255 });
    } else if (icon) {
      colors.set(app.id, { color: icon });
    } else {
      colors.set(app.id, { color: next < FALLBACK_COUNT ? `var(--series-${next + 1})` : "var(--series-other)" });
      next += 1;
    }
  }
  if (grays.length === 1) {
    colors.set(grays[0].id, { gray: grays[0].level });
  } else {
    // Sorting is stable, so icons that are exactly as light keep their install order.
    grays
      .sort((a, b) => a.level - b.level)
      .forEach((entry, i) => colors.set(entry.id, { gray: i / (grays.length - 1) }));
  }
  return colors;
}
