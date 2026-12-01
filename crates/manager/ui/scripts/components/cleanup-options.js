import { t } from "../i18n/index.js";
import { h } from "../dom.js";
import { formatBytes } from "../format.js";
import { createCheckbox } from "./checkbox.js";

export function cleanupOptions({ cacheBytes, appsOpen }, { onCancel, onConfirm }) {
  const canClear = !appsOpen && cacheBytes > 0;
  const selection = { cache: canClear };
  const confirm = h("button", { class: "btn btn--large btn--primary", type: "button" });

  const updateConfirm = () => {
    const bytes = selection.cache ? cacheBytes : 0;
    confirm.textContent = bytes ? t("cleanup.confirm", { size: formatBytes(bytes) }) : t("cleanup.confirmEmpty");
    confirm.disabled = bytes === 0;
  };

  const cache = createCheckbox({
    label: t("cleanup.cache"),
    hint: appsOpen ? t("cleanup.cacheHintRunning") : t("cleanup.cacheHint"),
    detail: formatBytes(cacheBytes),
    checked: selection.cache,
    disabled: !canClear,
    onChange: (checked) => {
      selection.cache = checked;
      updateConfirm();
    },
  });

  confirm.addEventListener("click", () => onConfirm({ ...selection }));
  updateConfirm();

  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("cleanup.title")),
    h("p", { class: "sheet__desc" }, t("cleanup.desc")),
    h("div", { class: "sheet__body" }, cache.node),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      confirm,
    ),
  );
}
