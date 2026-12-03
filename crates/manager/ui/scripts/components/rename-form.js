import { t } from "../i18n/index.js";
import { h } from "../dom.js";

const MAX_CHARS = 80;

/** A sheet to rename an app. Enter saves, the name must not be empty. */
export function renameForm(app, { onCancel, onConfirm }) {
  const input = h("input", {
    class: "text-field",
    type: "text",
    value: app.name,
    maxlength: String(MAX_CHARS),
    "aria-label": t("rename.label"),
    spellcheck: "false",
  });
  const save = h("button", { class: "btn btn--large btn--primary", type: "button" }, t("common.save"));
  const submit = () => {
    const name = input.value.trim();
    if (name) onConfirm(name, save);
  };
  const sync = () => {
    save.disabled = !input.value.trim();
  };
  save.addEventListener("click", submit);
  input.addEventListener("input", sync);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      submit();
    }
  });
  // Select the whole name once the sheet is on screen, ready to type over.
  requestAnimationFrame(() => {
    input.focus();
    input.select();
  });
  return h(
    "div",
    {},
    h("h2", { class: "sheet__title" }, t("rename.title")),
    h("p", { class: "sheet__desc" }, t("rename.desc")),
    h("div", { class: "sheet__body" }, input),
    h(
      "div",
      { class: "sheet__footer" },
      h("button", { class: "btn btn--large btn--gray", type: "button", onclick: onCancel }, t("common.cancel")),
      save,
    ),
  );
}
