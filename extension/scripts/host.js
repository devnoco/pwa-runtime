import { t } from "./i18n.js";

const HOST = "com.pwa_runtime.host";

export class HostUnavailableError extends Error {}

export function sendToHost(message) {
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(HOST, message, (reply) => {
      const error = chrome.runtime.lastError;
      if (!error) return resolve(reply);
      const unavailable = /not found|not registered|forbidden|exited/i.test(error.message);
      reject(unavailable ? new HostUnavailableError(error.message) : new Error(error.message));
    });
  });
}

export async function expectOk(message) {
  const reply = await sendToHost(message);
  if (!reply?.ok) throw new Error(reply?.message ?? reply?.error ?? t("noReply"));
  return reply;
}
