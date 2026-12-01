const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]"]);

export function parseUrl(raw) {
  try {
    return new URL(raw);
  } catch {
    return null;
  }
}

export function isInstallable(url) {
  return url.protocol === "https:" || (url.protocol === "http:" && LOOPBACK.has(url.hostname));
}

export function withoutQuery(url) {
  const copy = new URL(url);
  copy.search = "";
  copy.hash = "";
  return copy.toString();
}
