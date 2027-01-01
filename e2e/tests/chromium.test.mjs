import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import test from "node:test";
import en from "../../src/i18n/locales/en.json" with { type: "json" };
import { withApp } from "../lib/app.mjs";
import { CdpClient, processCommandLine } from "../lib/cdp.mjs";
import { teamCloud } from "../lib/cloud.mjs";
import { stubCommand } from "../lib/stubs.mjs";

async function createLocal(app, engine, count, name = "Local") {
  await stubCommand(app, "is_geoip_database_available", true);
  await stubCommand(app, "get_profile_creation_allowance", {
    remaining: 0,
    retry_after_secs: 900,
  });
  await app.session.command("POST", "/window/rect", {
    width: 1280,
    height: 900,
  });
  await app.clickSelector('[data-slot="new-button"]');
  await app.waitFor(
    () =>
      app.execute(
        `return !!document.querySelector('[data-slot="hourly-limit"]');`,
      ),
    {
      description: "Wayfern creation is unavailable",
    },
  );
  await app.fillSelector("#profile-name", name);
  await app.clickSelector("#profile-engine");
  await app.clickSelector(`[data-engine="${engine}"]`);
  await app.waitFor(
    () =>
      app.execute(
        `return !!document.querySelector('#engine-hint') && !document.querySelector('#profile-os');`,
      ),
    {
      description: "local engine with no device selection",
    },
  );
  if (count > 1) await app.fillSelector("#profile-count", String(count));
  await app.clickSelector('[data-slot="profile-create-submit"]');
  const list = () => app.invoke("list_browser_profiles");
  await app.waitFor(async () => (await list()).length === count, {
    description: `${count} separate ${engine} profiles`,
  });
  const profiles = await list();

  for (const profile of profiles) {
    assert.equal(profile.browser, engine);
    assert.ok(!profile.wayfern_config);
  }
  return profiles;
}

test("six system Chromium profiles can run together and stop independently", async () => {
  await withApp(
    "chromium",
    async (app) => {
      const profiles = await createLocal(app, "system-chromium", 6);
      const list = () => app.invoke("list_browser_profiles");
      const running = [];
      try {
        for (const profile of profiles) {
          let live;
          if (running.length === 5) {
            // The sixth launch goes through the same Run button a person uses.
            const run = `[data-launch-control="${profile.id}"]`;
            await app.clickSelector(run);
            await app.waitFor(
              () =>
                app.execute(
                  "return document.querySelector(arguments[0])?.dataset.running === 'true';",
                  [run],
                ),
              { description: "sixth profile running in the table" },
            );
            live = (await list()).find((p) => p.id === profile.id);
          } else {
            live = await app.invoke("launch_browser_profile", {
              profile,
              url: `${process.env.DONUT_E2E_FIXTURE_URL}/health`,
            });
          }
          running.push(live);
          assert.ok(live.process_id);
        }
        assert.equal(new Set(running.map((p) => p.process_id)).size, 6);
        for (const profile of running) {
          assert.equal(
            await app.invoke("check_browser_status", { profile }),
            true,
          );
        }
        const last = running.at(-1);
        await app.invoke("kill_browser_profile", { profile: last });
        running.pop();
        assert.equal(
          await app.invoke("check_browser_status", { profile: last }),
          false,
        );
        for (const profile of running) {
          assert.equal(
            await app.invoke("check_browser_status", { profile }),
            true,
          );
        }
      } finally {
        for (const profile of running) {
          await app.invoke("kill_browser_profile", { profile });
        }
      }
    },
    { seedDownloadedBrowser: true },
  );
});

async function readInBrowser(app, id, expression, background = false) {
  const profiles = await app.invoke("list_browser_profiles");
  const profile = profiles.find((p) => p.id === id);
  const launched = await app.invoke("launch_browser_profile", {
    profile,
    background,
    url: `${process.env.DONUT_E2E_FIXTURE_URL}/local-storage`,
  });
  let cdp;
  try {
    const port = processCommandLine(launched.process_id).match(
      /--remote-debugging-port=(\d+)/,
    )?.[1];
    assert.ok(port);
    cdp = await CdpClient.connect(Number(port));
    await cdp.waitFor('location.pathname === "/local-storage"');
    return await cdp.evaluate(expression);
  } finally {
    cdp?.close();
    await app.invoke("kill_browser_profile", { profile: launched });
    await app.waitFor(
      async () =>
        !(await app.invoke("check_browser_status", { profile: launched })),
      { description: "browser stopped" },
    );
  }
}

test("Brave profiles launch the installed Brave browser", async () => {
  await withApp(
    "brave",
    async (app) => {
      const [profile] = await createLocal(app, "system-brave", 1);
      assert.equal(
        await readInBrowser(app, profile.id, "navigator.brave?.isBrave()"),
        true,
      );
    },
    { seedDownloadedBrowser: true },
  );
});

// Solid input makes a missing or disabled extension fail the test. No hardware,
// account or live browsing data enters these comparisons.
const readings = `(async () => {
  const c = document.createElement("canvas");
  c.width = c.height = 16;
  const ctx = c.getContext("2d");
  ctx.fillStyle = "#2468ac";
  ctx.fillRect(0,0,16,16);
  const raw = Array.from(ctx.getImageData(0,0,16,16).data).filter((_, i) => i % 4 === 0);
  const url = c.toDataURL();
  const blob = await new Promise(resolve => c.toBlob(resolve));
  const data = Array.from(new Uint8Array(await blob.arrayBuffer()));
  const ac = new OfflineAudioContext(1,128,44100);
  const src = ac.createConstantSource();
  src.offset.value = 0.5;
  src.connect(ac.destination);
  src.start();
  const result = await ac.startRendering();
  const samples = Array.from(result.getChannelData(0));
  return {raw, url, data, samples};
})()`;

test("Mochi preserves protected readings across restarts and separates profiles", async () => {
  await withApp(
    "persistent",
    async (app) => {
      const [a, b] = await createLocal(app, "mochi-chromium", 2);
      const first = await readInBrowser(app, a.id, readings);
      const second = await readInBrowser(app, b.id, readings);
      for (const sample of [first, second]) {
        assert.deepEqual(new Set(sample.raw), new Set([36, 37]));
        assert.ok(new Set(sample.samples).size > 1);
      }
      for (const key of Object.keys(first))
        assert.notDeepEqual(first[key], second[key], key);
      assert.deepEqual(await readInBrowser(app, a.id, readings), first);
      assert.deepEqual(await readInBrowser(app, a.id, readings, true), first);
    },
    { seedDownloadedBrowser: true },
  );
});

const privateDesktop =
  process.platform === "linux" &&
  existsSync("/usr/bin/Xephyr") &&
  process.env.DONUT_E2E_HEADED !== "1";

function desktopState(profile) {
  // The harness starts this test on its own Xvfb display. The parent is
  // realized before Chrome starts, and must be unmapped until Show.
  const result = spawnSync(
    "xwininfo",
    ["-name", `${profile.name} — Mochi Browser`],
    { encoding: "utf8", timeout: 1500 },
  );
  if (result.error) throw result.error;
  return result.stdout.match(/Map State: (\w+)/)?.[1] ?? "gone";
}

async function checkBackground(app, profile) {
  const args = processCommandLine(profile.process_id);
  const ids = await app.invoke("list_background_profiles", {
    revealableOnly: true,
  });
  if (privateDesktop) {
    assert.equal(
      ids.includes(profile.id),
      true,
      "background browser has a private display",
    );
    assert.doesNotMatch(args, /--headless/);
    assert.match(args, /--ozone-platform=x11/);
    assert.equal(desktopState(profile), "IsUnMapped");
  } else if (!ids.includes(profile.id)) {
    assert.match(args, /--headless=new/);
  }
}

// Xvfb only. Exercise the real GTK buttons when xdotool is installed.
// The agent console can also take control and release it independently.
async function checkTakeover(app, profile, port, cdp, requestRun) {
  const args = { profileId: profile.id };
  const endpoint = await app.invoke("get_profile_debug_endpoint", args);
  assert.equal(endpoint.port, port);
  assert.equal(new URL(endpoint.ws_url).port, String(port));
  const held = async () =>
    (await app.invoke("get_agent_console")).holds.some(
      (hold) => hold.profile_id === profile.id,
    );
  const pointer = (...commands) => {
    const info = execFileSync(
      "xwininfo",
      ["-name", `${profile.name} — Mochi Browser`],
      { encoding: "utf8" },
    );
    const id = info.match(/Window id: (0x\w+)/)[1];
    const width = Number(info.match(/Width: (\d+)/)[1]);
    execFileSync("xdotool", [
      "windowfocus",
      id,
      "mousemove",
      "--window",
      id,
      ...(commands.length
        ? commands
        : [String(width - 110), "22", "click", "1"]),
    ]);
  };
  const buttons = spawnSync("xdotool", ["version"]).status === 0;
  await app.invoke("show_profile_window", args);
  await app.waitFor(() => desktopState(profile) === "IsViewable");
  assert.equal(await held(), false, "Show leaves automation running");
  const second = await CdpClient.connect(port);
  try {
    if (buttons) {
      // A wide target avoids depending on the browser's toolbar height.
      await cdp.evaluate(`document.querySelector("#fixture-input").style.cssText =
        "position:fixed;inset:0;width:100%;height:100%;font-size:24px"`);
      pointer();
    } else await app.invoke("take_over_profile", args);
    await app.waitFor(held, { description: "the person has control" });
    for (const route of ["run", "open-url", "kill"]) {
      const refused = await requestRun(route);
      assert.equal(refused.status, 409);
      assert.equal((await refused.json()).code, "PROFILE_HELD_BY_HUMAN");
    }
    if (buttons) pointer("200", "400", "click", "1", "type", "Manual input");

    // A held profile must never block the DevTools port of a different one.
    const {
      created: [brave],
    } = await app.invoke("bulk_create_profiles", {
      settings: {},
      name: "Independent",
      count: 1,
      localEngine: "system-brave",
    });
    const other = await app.invoke("launch_browser_profile", {
      profile: brave,
      background: true,
      url: `${process.env.DONUT_E2E_FIXTURE_URL}/local-storage`,
    });
    let separate;
    try {
      const debug = await app.invoke("get_profile_debug_endpoint", {
        profileId: brave.id,
      });
      separate = await CdpClient.connect(debug.port);
      assert.equal(await separate.evaluate("navigator.brave.isBrave()"), true);
    } finally {
      separate?.close();
      await app.invoke("kill_browser_profile", { profile: other });
    }

    let completed = 0;
    const commands = [cdp, second].map((client) =>
      client.evaluate("window.sessionMarker").then((value) => {
        completed++;
        return value;
      }),
    );
    await app.invoke("show_profile_window", { ...args, hide: true });
    await app.waitFor(() => desktopState(profile) === "IsUnMapped");
    assert.equal(await held(), true, "hiding keeps the hold");
    await app.invoke("show_profile_window", args);
    await app.waitFor(() => desktopState(profile) === "IsViewable");
    await new Promise((resolve) => setTimeout(resolve, 250));
    assert.equal(completed, 0, "both existing DevTools clients are paused");
    if (buttons) pointer();
    else await app.invoke("hand_back_profile", args);
    await app.waitFor(async () => !(await held()), {
      description: "Resume returns control to automation",
    });
    await app.waitFor(() => completed === 2, {
      description: "both DevTools clients resume without reconnecting",
    });
    assert.deepEqual(await Promise.all(commands), [
      "uninterrupted",
      "uninterrupted",
    ]);
    if (buttons) {
      assert.equal(
        await cdp.evaluate('document.querySelector("#fixture-input").value'),
        "Manual input",
      );
    }
    await app.invoke("take_over_profile", args);
    await app.invoke("set_agents_paused", { paused: true });
    await app.invoke("hand_back_profile", args);
    const refused = await requestRun();
    assert.equal(refused.status, 409);
    assert.equal((await refused.json()).code, "AGENT_PAUSED");
    await app.invoke("set_agents_paused", { paused: false });
    await app.invoke("show_profile_window", { ...args, hide: true });
  } finally {
    second.close();
  }
}

test("automation stays off the desktop and a regular Run still opens a window", async () => {
  const cloud = await teamCloud({ roles: { ann: "owner" } });
  try {
    await withApp(
      "background",
      async (app) => {
        const [profile] = await createLocal(
          app,
          "system-chromium",
          1,
          "1. Mochi Studio - Editorial",
        );
        const current = async () =>
          (await app.invoke("list_browser_profiles")).find(
            (p) => p.id === profile.id,
          );
        const run = `[data-launch-control="${profile.id}"]`;
        const waitRunning = (expected) =>
          app.waitFor(
            () =>
              app.execute(
                "const el = document.querySelector(arguments[0]); return !!el && (el.dataset.running === 'true') === arguments[1];",
                [run, expected],
              ),
            { description: `profile running = ${expected}` },
          );
        const stop = async () => {
          const live = await current();
          if (live?.process_id)
            await app.invoke("kill_browser_profile", { profile: live });
        };
        const isHidden = async () =>
          (await app.invoke("list_background_profiles")).includes(profile.id);
        try {
          await app.execute(
            `document.querySelector(arguments[0]).dispatchEvent(
            new MouseEvent("contextmenu", {bubbles:true, cancelable:true, button:2,clientX:250,clientY:180})
          );`,
            [run],
          );
          await app.clickSelector('[data-slot="profile-run-background"]');
          await waitRunning(true);
          assert.equal(await isHidden(), true);
          await checkBackground(app, await current());
          if (privateDesktop) {
            const first = (await current()).process_id;
            await app.execute(
              `document.querySelector(arguments[0]).dispatchEvent(
                new MouseEvent("contextmenu", {bubbles:true, cancelable:true, button:2,clientX:250,clientY:180})
              );`,
              [run],
            );
            await app.clickSelector('[data-slot="profile-row-show-window"]');
            await app.waitFor(() => desktopState(profile) === "IsViewable", {
              description: "private window shown",
            });
            await app.invoke("show_profile_window", {
              profileId: profile.id,
              hide: true,
            });
            await app.waitFor(() => desktopState(profile) === "IsUnMapped", {
              description: "private window hidden",
            });
            assert.equal((await current()).process_id, first);
          }
          await stop();
          await waitRunning(false);
          if (privateDesktop)
            await app.waitFor(() => desktopState(profile) === "gone", {
              description: "private desktop released",
            });

          await app.invoke("cloud_exchange_device_code", { code: "ann" });
          await app.waitForText(en.paidWelcome.later);
          await app.clickTextIn(
            '[data-slot="paid-welcome"]',
            en.paidWelcome.later,
          );
          const saved = await app.invoke("save_app_settings", {
            settings: {
              ...(await app.invoke("get_app_settings")),
              api_enabled: true,
              api_port: 0,
              api_token: null,
            },
          });
          const port = await app.invoke("start_api_server", { port: 0 });
          const requestRun = (route = "run", headless = false) =>
            fetch(
              `http://127.0.0.1:${port}/v1/profiles/${profile.id}/${route}`,
              {
                method: "POST",
                headers: {
                  authorization: `Bearer ${saved.api_token}`,
                  "content-type": "application/json",
                },
                body: JSON.stringify({
                  headless,
                  url: `${process.env.DONUT_E2E_FIXTURE_URL}/local-storage`,
                }),
              },
            );
          const started = await requestRun();
          assert.equal(started.status, 200);
          const info = await started.json();
          assert.equal(info.headless, true);
          assert.equal(info.attached, false);
          await waitRunning(true);
          assert.equal(await isHidden(), true);
          await checkBackground(app, await current());
          const cdp = await CdpClient.connect(info.remote_debugging_port);
          try {
            await cdp.waitFor('location.pathname === "/local-storage"');
            const { targetId } = await cdp.command("Target.createTarget", {
              url: "about:blank",
              newWindow: true,
            });
            await cdp.command("Target.activateTarget", { targetId });
            await cdp.command("Target.closeTarget", { targetId });
            await cdp.command("Page.bringToFront", {});
            if (privateDesktop) {
              assert.equal(desktopState(profile), "IsUnMapped");
              await cdp.evaluate('window.sessionMarker = "uninterrupted"');
              const pid = (await current()).process_id;
              await checkTakeover(
                app,
                profile,
                info.remote_debugging_port,
                cdp,
                requestRun,
              );
              for (const hide of [false, true, false, true]) {
                await app.invoke("show_profile_window", {
                  profileId: profile.id,
                  hide,
                });
                await app.waitFor(
                  () =>
                    desktopState(profile) ===
                    (hide ? "IsUnMapped" : "IsViewable"),
                  { description: "window toggled" },
                );
                assert.equal((await current()).process_id, pid);
                assert.equal(
                  await cdp.evaluate("window.sessionMarker"),
                  "uninterrupted",
                );
              }
            }
          } finally {
            cdp.close();
          }
          const attached = await requestRun();
          assert.equal(attached.status, 200);
          const reattached = await attached.json();
          assert.equal(reattached.attached, true);
          assert.equal(
            reattached.remote_debugging_port,
            info.remote_debugging_port,
          );
          await stop();
          await waitRunning(false);
          assert.equal((await requestRun("open-url")).status, 200);
          await waitRunning(true);
          assert.equal(await isHidden(), true);
          await checkBackground(app, await current());
          await stop();
          await waitRunning(false);
          const pure = await requestRun("run", true);
          assert.equal(pure.status, 200);
          await waitRunning(true);
          assert.match(
            processCommandLine((await current()).process_id),
            /--headless=new/,
          );
          assert.deepEqual(
            await app.invoke("list_background_profiles", {
              revealableOnly: true,
            }),
            [],
          );
          await stop();
          await waitRunning(false);
          await app.clickSelector(run);
          await waitRunning(true);
          const visible = (await current()).process_id;
          assert.doesNotMatch(processCommandLine(visible), /--headless/);
          assert.equal(await isHidden(), false);
          assert.equal(
            (await requestRun()).status,
            409,
            "automation leaves a visible profile alone",
          );
          assert.equal((await requestRun("open-url")).status, 409);
          assert.equal((await current()).process_id, visible);
          await app.invoke("save_app_settings", {
            settings: {
              ...(await app.invoke("get_app_settings")),
              background_automation: false,
            },
          });
          const optedIn = await requestRun();
          assert.equal(optedIn.status, 200);
          assert.equal((await optedIn.json()).headless, false);
          assert.equal((await current()).process_id, visible);
        } finally {
          await stop();
        }
      },
      { seedDownloadedBrowser: true, extraEnv: cloud.env },
    );
  } finally {
    await cloud.close();
  }
});
