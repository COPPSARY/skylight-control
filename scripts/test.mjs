// Builds all tests once, then runs the test programs side by side.
//   node scripts/test.mjs [arguments for cargo]
import { spawn, spawnSync } from "node:child_process";
import { dirname } from "node:path";

const build = spawnSync(
  "cargo", ["test", "--workspace", "--locked", "--no-run", "--message-format=json", ...process.argv.slice(2)],
  { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", maxBuffer: 1 << 28 },
);
const lines = (build.stdout ?? "").split("\n").filter((l) => l.startsWith("{")).map((l) => JSON.parse(l));
if (build.status !== 0) {
  for (const l of lines) if (l.reason === "compiler-message") process.stderr.write(l.message.rendered ?? "");
  process.exit(build.status ?? 1);
}
const programs = lines.filter((l) => l.reason === "compiler-artifact" && l.profile.test && l.executable);
if (!programs.length) throw new Error("No tests were built.");
const results = await Promise.all(programs.map((p) => new Promise((done) => {
  // As cargo does it: from the folder of the package.
  const run = spawn(p.executable, [], { cwd: dirname(p.manifest_path) });
  let said = "";
  run.stdout.on("data", (d) => (said += d));
  run.stderr.on("data", (d) => (said += d));
  run.on("close", (code) => done({ name: p.target.name, code, said }));
})));
for (const { name, code, said } of results) {
  console.log(`${name}: ${said.match(/test result: .*/)?.[0] ?? `ended with ${code}`}`);
  if (code !== 0) console.log(said);
}
process.exit(results.some((r) => r.code !== 0) ? 1 : 0);
