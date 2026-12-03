import { locale } from "./locale.js";
import ko from "./ko.js";
import en from "./en.js";

const messages = { ko, en }[locale];

export { locale };

export function t(key, params = {}) {
  const value = messages[key] ?? en[key];
  if (value === undefined) return key;
  // A message function also gets `t`, to build on other messages (a delay inside a sentence, say).
  return typeof value === "function" ? value(params, t) : value;
}

export function errorText(reply) {
  return reply.code ? t(`error.${reply.code}`) : reply.error;
}

export function applyStaticText(root = document) {
  document.documentElement.lang = locale;
  document.title = t("document.title");
  for (const node of root.querySelectorAll("[data-i18n]")) node.textContent = t(node.dataset.i18n);
  for (const node of root.querySelectorAll("[data-i18n-label]")) node.setAttribute("aria-label", t(node.dataset.i18nLabel));
}
