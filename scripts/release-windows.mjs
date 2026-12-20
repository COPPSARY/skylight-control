import { readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";

const config = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const key = join(homedir(), ".tauri", "armourless.key");
if (readFileSync(key + ".pub", "utf8").trim() !== config.plugins.updater.pubkey) {
  throw new Error("Signing key does not match the installed updater.");
}
execFileSync(process.execPath, [
  "node_modules/@tauri-apps/cli/tauri.js", "build", "--config",
  JSON.stringify({ bundle: { createUpdaterArtifacts: true } }),
], {
  stdio: "inherit",
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "" },
});
const dir = "src-tauri/target/release/bundle/nsis";
const version = config.version;
const file = `Armourless_${version}_x64-setup.exe`;
const signature = readFileSync(join(dir, file + ".sig"), "utf8").trim();
const url = `https://github.com/nithkidd/Armourless/releases/download/v${version}/${file}`;
writeFileSync(join(dir, "latest.json"), JSON.stringify({
  version, pub_date: new Date().toISOString(), platforms: { "windows-x86_64": { url, signature } },
}, null, 2));
console.log(`Ready for release v${version} in ${dir}: ${file} and latest.json`);
