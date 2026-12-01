import { t } from "./i18n/index.js";

export const stateLabel = (state) => (state === "closed" ? "" : t(`state.${state}`));
export const isOpen = (state) => state !== "closed";
export const badgeTone = (state) => (state === "active" ? "active" : "quiet");
