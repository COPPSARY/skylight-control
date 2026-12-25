// Runs a command for Linux in Docker, by default all tests. The project is
// mounted read-only; build output stays in a Docker volume.
//   node scripts/linux.mjs [command ...]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const run = (...args) => {
  const { status, error } = spawnSync("docker", args, { stdio: "inherit" });
  if (error) console.error(error.message);
  if (status !== 0) process.exit(status ?? 1);
};
const command = process.argv.slice(2);
run("build", "-q", "-t", "skylight-control-linux", `${root}/docker`);
run(
  "run", "--rm",
  "-v", `${root}:/src:ro`,
  "-v", "skylight-control-target:/target",
  "-v", "skylight-control-registry:/home/dev/.cargo/registry",
  "skylight-control-linux",
  ...(command.length ? command : ["cargo", "test", "--locked", "--workspace"]),
);
