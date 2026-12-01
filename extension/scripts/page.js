export async function activeTab() {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  return tab ?? null;
}

function readPage() {
  const href = (selector) => document.querySelector(selector)?.href ?? null;
  return {
    manifest: href('link[rel~="manifest"]'),
    icon: href('link[rel~="apple-touch-icon"]') ?? href('link[rel~="icon"]'),
    title: document.title,
  };
}

export async function inspectPage(tabId) {
  const [frame] = await chrome.scripting.executeScript({ target: { tabId }, func: readPage });
  return frame?.result ?? { manifest: null, icon: null, title: "" };
}
