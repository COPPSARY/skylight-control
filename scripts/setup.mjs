// Builds target/setup/SkylightControlSetup.exe, which installs Skylight Control on Windows.
//   node scripts/setup.mjs                    the program and its setup
//   node scripts/setup.mjs --program <exe>    a setup for a program that is there already, with its helper beside it
//   node scripts/setup.mjs --name <name>      installs beside the real one, for trying it out
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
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
