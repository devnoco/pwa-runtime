const SUPPORTED = ["ko", "en"];

function detect() {
  const tags = [window.__pwaLang, ...(navigator.languages ?? [navigator.language])];
  for (const tag of tags) {
    const base = tag?.toLowerCase().split("-")[0];
    if (SUPPORTED.includes(base)) return base;
  }
  return "en";
}

export const locale = detect();
