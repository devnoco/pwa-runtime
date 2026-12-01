import { locale } from "./i18n/locale.js";

const UNITS = [
  [1024 ** 3, "GB", 1],
  [1024 ** 2, "MB", 1],
  [1024, "KB", 0],
];

export function formatBytes(bytes) {
  for (const [size, unit, digits] of UNITS) {
    if (bytes >= size) {
      const value = new Intl.NumberFormat(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits });
      return `${value.format(bytes / size)} ${unit}`;
    }
  }
  return `${bytes} B`;
}

export function hostOf(origin) {
  return origin.replace(/^https?:\/\//, "");
}
