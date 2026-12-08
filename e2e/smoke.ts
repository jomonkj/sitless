// Full-app smoke test, run in CI on Ubuntu under xvfb:
//
//   xvfb-run -a bun e2e/smoke.ts target/debug/sitless
//
// Starts the real app through tauri-driver (WebDriver on port 4444) with a
// fresh data folder, clicks "I understand, start" on the first-run screen,
// and passes once a pause window (`#/pause`) is open. It speaks plain
// WebDriver over fetch, so it needs no test packages.

import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const DRIVER = "http://127.0.0.1:4444";
const app = resolve(process.argv[2] ?? "target/debug/sitless");

// A fresh install whose first break comes after 5 seconds of sitting.
// Active all day, so the test passes at any CI hour; idle time from the
// untouched xvfb display must never count as being away.
const dataDir = mkdtempSync(join(tmpdir(), "sitless-smoke-"));
writeFileSync(
  join(dataDir, "config.toml"),
  '[active_hours]\nstart_time = "00:00"\nend_time = "24:00"\n',
);
const env = {
  ...process.env,
  SITLESS_DATA_DIR: dataDir,
  SITLESS_SITTING_SECS: "5",
  SITLESS_IDLE_SECS: "86400",
};

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function call(method: string, path: string, body?: unknown): Promise<any> {
  const res = await fetch(`${DRIVER}${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json: any = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error(`${method} ${path}: ${res.status} ${JSON.stringify(json.value ?? json)}`);
  }
  return json.value;
}

/** Retry `step` until it returns a value or `ms` pass. */
async function waitFor<T>(what: string, ms: number, step: () => Promise<T | undefined>): Promise<T> {
  const end = Date.now() + ms;
  let last: unknown;
  while (Date.now() < end) {
    try {
      const value = await step();
      if (value !== undefined) return value;
    } catch (e) {
      last = e;
    }
    await sleep(500);
  }
  throw new Error(`timed out waiting for ${what}${last ? `: ${last}` : ""}`);
}

const driver = spawn("tauri-driver", [], { env, stdio: "inherit" });
driver.on("error", (e) => {
  console.error(`fail: could not start tauri-driver (cargo install tauri-driver --locked): ${e.message}`);
  process.exit(1);
});
let session: string | undefined;
let failed = false;
try {
  await waitFor("tauri-driver", 30_000, async () => ((await call("GET", "/status")) ? true : undefined));
  const created = await call("POST", "/session", {
    capabilities: {
      alwaysMatch: { browserName: "wry", "tauri:options": { application: app } },
    },
  });
  session = created.sessionId as string;
  const s = `/session/${session}`;
  console.log("session started; looking for the first-run screen");

  const start = await waitFor("the start button", 60_000, async () => {
    const el = await call("POST", `${s}/element`, {
      using: "xpath",
      value: "//button[normalize-space()='I understand, start']",
    });
    const id = Object.values(el)[0] as string;
    return (await call("GET", `${s}/element/${id}/enabled`)) ? id : undefined;
  });
  await call("POST", `${s}/element/${start}/click`, {});
  console.log("started; waiting for the pause screen");

  const pause = await waitFor("a pause window", 60_000, async () => {
    const handles: string[] = await call("GET", `${s}/window/handles`);
    for (const handle of handles) {
      try {
        await call("POST", `${s}/window`, { handle });
        const url: string = await call("GET", `${s}/url`);
        if (url.includes("#/pause")) return url;
      } catch {
        // The window closed while we looked (the first-run screen).
      }
    }
    return undefined;
  });
  console.log(`pass: pause screen open at ${pause}`);
} catch (e) {
  failed = true;
  console.error(`fail: ${e instanceof Error ? e.message : e}`);
} finally {
  if (session) await call("DELETE", `/session/${session}`).catch(() => {});
  driver.kill();
}
process.exit(failed ? 1 : 0);
