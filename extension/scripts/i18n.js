export function t(key, ...substitutions) {
  return chrome.i18n.getMessage(key, substitutions) || key;
}

export function applyStaticText(root = document) {
  document.documentElement.lang = chrome.i18n.getUILanguage();
  for (const node of root.querySelectorAll("[data-i18n]")) node.textContent = t(node.dataset.i18n);
}
