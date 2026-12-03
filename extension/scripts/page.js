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

const UNREADABLE = { manifest: null, icon: null, title: "" };

// Some pages refuse extension scripts (the browser's own extension store, for example). The runtime
// reads the page itself when installing, so the popup carries on with what the tab shows.
export async function inspectPage(tabId) {
  try {
    const [frame] = await chrome.scripting.executeScript({ target: { tabId }, func: readPage });
    return frame?.result ?? UNREADABLE;
  } catch {
    return UNREADABLE;
  }
}
