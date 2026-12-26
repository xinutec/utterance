import {
  expectBackGoesUp,
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
  expectRecoversFromMissingBundle,
  expectViewportIsPhone,
} from "@xinutec/ui-harness";
import { routesFrom, screens } from "@xinutec/ui-harness/routes";

import { TAKE, expect, refuse, test } from "./mocks";

/**
 * What holds for every screen, against the built app at phone width: collisions and
 * overflow read fine in source and only show in a browser.
 */

/** The dot of a part lies on the mood it is playing, whose name is beside it. */
const UNDER_A_DOT = [".mark"];

/** A disabled button lets a finger through to what is behind it, and so reads as covered. */
const PRESSABLE = 'button:enabled, a[href], [role="button"]:not(:disabled)';

test("the checks really run at phone width", async ({ page }) => {
  await page.goto("/");
  await expectViewportIsPhone(page);
});

for (const { route, url } of screens(routesFrom("e2e/routes.json"), { id: TAKE.id })) {
  test(`back from ${route} as the first screen goes up`, async ({ page }) => {
    await expectBackGoesUp(page, url);
  });

  // The phone everybody has, and the narrowest one anybody still does.
  for (const width of [412, 360]) {
    test(`${route} lays out cleanly at ${width}`, async ({ page }, testInfo) => {
      await page.setViewportSize({ width, height: 780 });
      await page.goto(url);
      await page.waitForLoadState("networkidle");
      await expectCleanLayout(page, testInfo);
      await expectNoStarvedText(page, testInfo);
      await expectNoOccludedControls(page, testInfo, PRESSABLE, UNDER_A_DOT);
    });
  }
}

test("the sign-in wall lays out cleanly, with nothing behind it", async ({ page }, testInfo) => {
  await page.route("**/api/**", (r) =>
    refuse(r, 401, { code: "not_authenticated", message: "sign in to continue" }),
  );
  await page.goto("/");
  await page.getByRole("link", { name: "Sign in with Nextcloud" }).waitFor();

  // Replaced, not covered: an app behind it would already have fetched.
  await expect(page.locator("mat-toolbar")).toHaveCount(0);
  await expectCleanLayout(page, testInfo);
  await expectNoStarvedText(page, testInfo);
});

test("a bundle a deploy removed reloads into the app, not a blank screen", async ({ page }) => {
  // The worker can serve an index naming a removed `main-*.js`, and the app's own
  // way to update is inside it; the recovery is inline in `src/index.html`.
  await expectRecoversFromMissingBundle(page, "/", "app-takes");
});
