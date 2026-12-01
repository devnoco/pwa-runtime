const pending = new Map();
let lastId = 0;

window.__pwaReply = (message) => {
  const resolve = pending.get(message.id);
  if (!resolve) return;
  pending.delete(message.id);
  resolve(message);
};

export function request(cmd, args = {}) {
  return new Promise((resolve) => {
    const id = ++lastId;
    pending.set(id, resolve);
    window.ipc.postMessage(JSON.stringify({ id, cmd, ...args }));
  });
}
