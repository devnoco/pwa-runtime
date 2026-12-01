// Generates the extension manifest "key" (public key) and the fixed extension ID it implies.
// The private key is never printed or saved (loading unpacked needs only the public key). Manage one separately if .crx packaging is ever needed.
// Usage: node extension/tools/gen-key.mjs
import { generateKeyPairSync, createHash } from "node:crypto";

const { publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
const der = publicKey.export({ type: "spki", format: "der" });
const key = der.toString("base64");
const id = [...createHash("sha256").update(der).digest().subarray(0, 16)]
  .map((b) => String.fromCharCode(97 + (b >> 4)) + String.fromCharCode(97 + (b & 15)))
  .join("");
console.log(JSON.stringify({ key, id }, null, 2));
