// Builds target/setup/SkylightControlSetup.exe, which installs Skylight Control on Windows.
//   node scripts/setup.mjs                    the program and its setup
//   node scripts/setup.mjs --program <exe>    a setup for a program that is there already, with its helper beside it
//   node scripts/setup.mjs --name <name>      installs beside the real one, for trying it out
//   node scripts/setup.mjs --plugin           no setup, but target/setup/control, the folder that comes with Skylight
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url)).replace(/[\\/]$/, "");
const option = (name) => {
  const at = process.argv.indexOf(name);
  return at < 0 ? undefined : process.argv[at + 1];
};
const name = option("--name") ?? "Skylight Control";
const version = /^version = "(\d+\.\d+\.\d+)"/m.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))[1];
const target = join(root, "target", "setup");
mkdirSync(target, { recursive: true });

let program = option("--program") && resolve(option("--program"));
if (!program) {
  // Otherwise the program would contain the folders of whoever built it.
  const cargo = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
  const flags = [[homedir(), "home"], [root, "src"], [cargo, "cargo"]].map(([from, to]) => `--remap-path-prefix=${from}=${to}`);
  execFileSync("cargo", ["build", "--release", "--locked", "-p", "control-app", "-p", "control-helper", "--target-dir", target], {
    cwd: root, stdio: "inherit", env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") },
  });
  program = join(target, "release", "skylight-control.exe");
}
// The part with administrator rights, which is installed only where a laptop needs it.
const helper = join(dirname(program), "skylight-control-helper.exe");
for (const file of [program, helper]) {
  const bytes = readFileSync(file);
  if (bytes.includes(homedir()) || bytes.includes(Buffer.from(homedir(), "utf16le"))) {
    throw new Error(`${file} contains the name of your user folder.`);
  }
  if (!bytes.includes(Buffer.from(version, "utf16le"))) throw new Error(`${file} is not version ${version}.`);
}

if (process.argv.includes("--plugin")) {
  const folder = join(target, "control");
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(join(folder, "licenses"), { recursive: true });
  const files = {
    "skylight-control.exe": program,
    "skylight-control-helper.exe": helper,
    "logo.png": join(root, "crates", "core", "assets", "logo.png"),
    "licenses/skylight-control.txt": join(root, "LICENSE"),
    "licenses/glass.txt": join(root, "crates", "glass", "LICENSE"),
    "licenses/notices.txt": join(root, "crates", "glass", "NOTICE"),
    "licenses/inter-font.txt": join(root, "crates", "glass", "assets", "ui-font-license.txt"),
  };
  for (const [to, from] of Object.entries(files)) copyFileSync(from, join(folder, to));
  const { name: title, description, author, ...rest } = JSON.parse(readFileSync(join(root, "packaging", "plugin", "plugin.json"), "utf8"));
  writeFileSync(join(folder, "plugin.json"), `${JSON.stringify({ name: title, description, author, version, ...rest }, null, 2)}\n`);
  console.log(`${folder}\nversion ${version}`);
  process.exit(0);
}

const makensis = [
  process.env.MAKENSIS,
  join(process.env["ProgramFiles(x86)"] ?? "", "NSIS", "makensis.exe"),
  join(process.env.LOCALAPPDATA ?? "", "tauri", "NSIS", "makensis.exe"),
].find((p) => p && existsSync(p));
if (!makensis) throw new Error("NSIS 3 is needed: https://nsis.sourceforge.io, or set MAKENSIS to makensis.exe.");
const output = join(target, `${name.replaceAll(" ", "")}Setup.exe`);
const define = { Version: version, Program: program, Helper: helper, Root: root, Output: output };
if (name !== "Skylight Control") {
  const id = name.replaceAll(" ", "");
  Object.assign(define, { App: name, Id: id, Old: `Old${id}`, OldData: `Old${id}Data` });
}
execFileSync(makensis, [
  "/V2", "/WX", "/INPUTCHARSET", "UTF8", ...Object.entries(define).map(([k, v]) => `/D${k}=${v}`),
  join(root, "packaging", "windows", "setup.nsi"),
], { stdio: "inherit" });
const setup = readFileSync(output);
console.log(`${output}\nversion ${version}, ${(setup.length / 1e6).toFixed(1)} MB, sha256 ${createHash("sha256").update(setup).digest("hex")}`);
