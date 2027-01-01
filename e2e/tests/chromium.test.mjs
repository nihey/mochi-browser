import assert from "node:assert/strict";
import test from "node:test";
import { withApp } from "../lib/app.mjs";
import { stubCommand } from "../lib/stubs.mjs";

test("six system Chromium profiles can run together and stop independently", async () => {
  await withApp(
    "chromium",
    async (app) => {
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
      await app.fillSelector("#profile-name", "Local");
      await app.clickSelector("#system-chromium");
      await app.waitFor(
        () =>
          app.execute(
            `return !!document.querySelector('#chromium-hint') && !document.querySelector('#profile-os');`,
          ),
        {
          description: "stock Chromium with no device selection",
        },
      );
      await app.fillSelector("#profile-count", "6");
      await app.clickSelector('[data-slot="profile-create-submit"]');
      const list = () => app.invoke("list_browser_profiles");
      await app.waitFor(async () => (await list()).length === 6, {
        description: "six separate profiles",
      });
      const profiles = await list();
      const running = [];
      try {
        for (const profile of profiles) {
          assert.equal(profile.browser, "system-chromium");
          assert.ok(!profile.wayfern_config);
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
