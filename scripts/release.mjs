// Bump the version everywhere, commit, tag and push. CI builds and publishes the release.
//   node scripts/release.mjs 0.2.0
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(v ?? "")) {
  console.error("usage: node scripts/release.mjs <major.minor.patch>");
  process.exit(1);
}
const sh = (c) => execSync(c, { stdio: "inherit" });
const edit = (file, fn) => writeFileSync(file, fn(readFileSync(file, "utf8")));

if (execSync("git status --porcelain").toString().trim()) {
  console.error("Commit or stash your changes first.");
  process.exit(1);
}
edit("app/tauri.conf.json", (s) => s.replace(/"version": "[^"]+"/, `"version": "${v}"`));
edit("Cargo.toml", (s) => s.replace(/(\[workspace\.package\]\nversion = )"[^"]+"/, `$1"${v}"`));
for (const f of ["package.json", "ui/package.json"]) edit(f, (s) => s.replace(/"version": "[^"]+"/, `"version": "${v}"`));
sh("cargo metadata --format-version 1 > NUL"); // refresh Cargo.lock
sh(`git commit -am "Release v${v}"`);
sh(`git tag -a v${v} -m "Capyplorer v${v}"`); // annotated, so --follow-tags pushes it
sh("git push --follow-tags");
console.log(`\nv${v} pushed. GitHub Actions is building the release.`);
