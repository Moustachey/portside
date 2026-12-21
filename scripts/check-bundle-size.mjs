// Fails the build if any installer exceeds Portside's size budget.
// Budget: 20 MB hard limit for macOS/Windows
// installers and Linux .deb/.rpm. AppImages bundle system libraries, so they
// get a separate, looser limit.
import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const MB = 1024 * 1024;
const LIMITS = [
  { ext: ".AppImage", max: Number(process.env.APPIMAGE_LIMIT_MB ?? 90) * MB },
  { ext: ".dmg", max: Number(process.env.INSTALLER_LIMIT_MB ?? 20) * MB },
  { ext: ".msi", max: Number(process.env.INSTALLER_LIMIT_MB ?? 20) * MB },
  { ext: "-setup.exe", max: Number(process.env.INSTALLER_LIMIT_MB ?? 20) * MB },
  { ext: ".deb", max: Number(process.env.INSTALLER_LIMIT_MB ?? 20) * MB },
  { ext: ".rpm", max: Number(process.env.INSTALLER_LIMIT_MB ?? 20) * MB },
];

function* walk(dir) {
  let entries = [];
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const e of entries) {
    const p = join(dir, e.name);
    if (e.isDirectory()) yield* walk(p);
    else yield p;
  }
}

let failed = false;
let found = 0;
for (const file of walk("src-tauri/target")) {
  if (!file.includes(`${join("bundle")}`)) continue;
  const rule = LIMITS.find((l) => file.endsWith(l.ext));
  if (!rule) continue;
  found++;
  const size = statSync(file).size;
  const ok = size <= rule.max;
  console.log(`${ok ? "ok  " : "FAIL"} ${(size / MB).toFixed(1).padStart(6)} MB  (limit ${rule.max / MB} MB)  ${file}`);
  if (!ok) failed = true;
}
if (found === 0) console.log("No installers found to check.");
process.exit(failed ? 1 : 0);
