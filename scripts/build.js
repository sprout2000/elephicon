// Builds the app with a build number such as "20270102.1": the date of the
// build and a number that is increased for each build of the same date.

import { readFileSync, writeFileSync } from "node:fs";

import { run } from "@tauri-apps/cli";

const file = new URL("../.build-number", import.meta.url);

const readLastBuildNumber = () => {
  try {
    return readFileSync(file, "utf8").trim();
  } catch (error) {
    if (error.code === "ENOENT") return "";
    throw error;
  }
};

const now = new Date();
const date = [
  now.getFullYear(),
  `${now.getMonth() + 1}`.padStart(2, "0"),
  `${now.getDate()}`.padStart(2, "0"),
].join("");

const [lastDate, lastCount] = readLastBuildNumber().split(".");
const count = lastDate === date ? Number(lastCount) + 1 : 1;
const buildNumber = `${date}.${count}`;

// Saved before the build, so that a number is never used twice.
writeFileSync(file, `${buildNumber}\n`);
console.log(`Build number: ${buildNumber}`);

// Shown in the About dialog on Windows and Linux. macOS reads it from the bundle.
process.env.ELEPHICON_BUILD_NUMBER = buildNumber;

const config = { bundle: { macOS: { bundleVersion: buildNumber } } };

try {
  await run(
    ["build", "--config", JSON.stringify(config), ...process.argv.slice(2)],
    "tauri",
  );
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
