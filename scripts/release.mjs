// Signs target/setup/SkylightControlSetup.exe and writes latest.json beside it, which
// is what installed copies read to update themselves. The setup is the one that the
// build server tried:
//   gh run download <run> -n SkylightControlSetup -D target/setup
//   node scripts/release.mjs
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const read = (...path) => readFileSync(join(root, ...path), "utf8");
const file = "SkylightControlSetup.exe";
const setup = join(root, "target", "setup", file);
const version = /^version = "(\d+\.\d+\.\d+)"/m.exec(read("Cargo.toml"))[1];
if (!readFileSync(setup).includes(Buffer.from(version, "utf16le"))) throw new Error(`${file} is not version ${version}.`);

const key = join(homedir(), ".tauri", "armourless.key");
const pub = Buffer.from(readFileSync(key + ".pub", "utf8").trim(), "base64").toString().trim().split("\n").at(-1);
if (!read("crates", "hardware", "src", "downloads", "upgrade.rs").includes(pub)) {
  throw new Error("The program takes no updates that are signed with this key.");
}
// The version is signed as well, so nobody can offer an old setup as a new one.
execFileSync(process.execPath, [
  join(root, "node_modules", "@tauri-apps", "cli", "tauri.js"), "signer", "sign",
  "-f", key, "-p", process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "", "--app-version", version, setup,
], { stdio: ["ignore", "ignore", "inherit"] });
const signature = readFileSync(setup + ".sig", "utf8").trim();
// 0.1.x only takes this address. GitHub forwards it to where the project is now.
const url = `https://github.com/nithkidd/Armourless/releases/download/v${version}/${file}`;
writeFileSync(join(root, "target", "setup", "latest.json"), JSON.stringify({
  version, pub_date: new Date().toISOString(), platforms: { "windows-x86_64": { url, signature } },
}, null, 2));
const bytes = readFileSync(setup);
console.log(`v${version}: ${file} and latest.json in target/setup\n${(bytes.length / 1e6).toFixed(1)} MB, sha256 ${createHash("sha256").update(bytes).digest("hex")}`);
