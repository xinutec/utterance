import {
  expectBackClosesOverlay,
  expectCanvasLegible,
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
} from "@xinutec/ui-harness";
import type { Page } from "@playwright/test";

import type { Kept, Piece } from "../src/app/models";
import { STUDIO, expect, piece, refuse, test } from "./mocks";

/** The address says what is playing: these settings, a moment after they are chosen. */
const expectSettings = (page: Page, settings: string): Promise<void> =>
  expect.poll(() => decodeURIComponent(new URL(page.url()).search)).toBe(settings);

const knob = (page: Page, name: string) => page.getByRole("slider", { name, exact: true });

/** The whole length the clock shows, as `0:24`. */
const length = (page: Page) => page.locator("app-transport .whole");

test("a take opens ready to play, in the first mood", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
  await expect(page.getByRole("button", { name: /^Choir/ })).toHaveAttribute("aria-pressed", "true");
  await expectSettings(page, "?mapping=tonnetz&voices=7");
});

test("play moves through the piece, and stop holds it there", async ({ page }) => {
  await page.goto(STUDIO);
  const clock = page.locator("app-transport .clock");
  await page.getByRole("button", { name: "Play" }).click();
  await expect(clock).toHaveText(/0:0[1-9] \/ 0:24/);

  await page.getByRole("button", { name: "Stop", exact: true }).click();
  const [stopped] = await clock.allInnerTexts();
  await page.waitForTimeout(1_200);
  await expect(clock).toHaveText(stopped ?? "nothing");
});

test("without repeat it stops at the end, however late that was asked", async ({ page }) => {
  await page.goto(`${STUDIO}?mapping=tonnetz&pace=2`);
  const clock = page.locator("app-transport .clock");
  await expect(clock).toHaveText("0:00 / 0:12");
  await page.getByRole("slider", { name: "Place in the piece" }).fill("830");
  await page.getByRole("button", { name: "Play", exact: true }).click();
  // By now the next round is waiting for this one to end. Looked at every frame: it is
  // a moment that does not last.
  await page.waitForFunction(() =>
    document.querySelector("app-transport .clock")?.textContent?.includes("0:11"),
  );
  await page.getByRole("button", { name: "Start again at the end" }).click();

  await expect(page.getByRole("button", { name: "Play", exact: true })).toBeVisible();
  await expect(clock).toHaveText("0:12 / 0:12");
  // And from the beginning again.
  await page.getByRole("button", { name: "Play", exact: true }).click();
  await expect(clock).toHaveText(/0:0[1-9] \/ 0:12/);
});

test("the place in the piece can be set from a keyboard", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
  const place = page.getByRole("slider", { name: "Place in the piece" });
  await place.press("End");
  await expect(place).toHaveAttribute("aria-valuetext", "0:24");
  await place.press("Home");
  await expect(place).toHaveAttribute("aria-valuetext", "0:00");
});

test("a knob changes the piece at once, and can be taken back", async ({ page }) => {
  await page.goto(STUDIO);
  const before = page.getByRole("radio", { name: "Before" });
  await expect(knob(page, "Voices")).toHaveValue("7");
  await expect(before).toBeDisabled();

  const asked = page.waitForRequest(/\/piece\?.*voices=8/);
  await knob(page, "Voices").press("ArrowRight");
  await asked;
  await expectSettings(page, "?mapping=tonnetz&voices=8");
  await expect(before).toBeEnabled();
  await expect(page.getByText("Now: brighter, fuller")).toBeVisible();

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(knob(page, "Voices")).toHaveValue("7");
  await expect(before).toBeDisabled();
});

test("before and now are two pieces, a tap apart", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(length(page)).toHaveText("/ 0:24");
  // As slow as it goes.
  await knob(page, "Pace").press("Home");
  await expect(length(page)).toHaveText("/ 2:00");

  await page.getByRole("radio", { name: "Before" }).click();
  await expect(length(page)).toHaveText("/ 0:24");
  await page.getByRole("radio", { name: "Now" }).click();
  await expect(length(page)).toHaveText("/ 2:00");
});

test("a mood brings its own knobs, and takes others away", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(knob(page, "Ring")).toHaveCount(0);
  await page.getByRole("button", { name: /^Glass/ }).click();

  await expect(knob(page, "Ring")).toHaveValue("5");
  // Bells sound one at a time.
  await expect(knob(page, "Voices")).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Glass/ })).toHaveAttribute("aria-pressed", "true");
  await expectSettings(page, "?mapping=notes&ring=5");
});

test("every control lays out cleanly, with somewhere to scroll from", async ({ page }, testInfo) => {
  // Tall enough to have all of them in view: what is off the screen is not checked.
  await page.setViewportSize({ width: 412, height: 2600 });
  await page.goto(STUDIO);
  // Everything there is: a texture and the bells, with every drawer open.
  await page.getByRole("button", { name: "Bells", exact: true }).click();
  const more = page.locator("app-controls").getByRole("button", { name: "More" });
  for (const left of [3, 2, 1]) {
    // Each turns into *Less* once it is open.
    await expect(more).toHaveCount(left);
    await more.first().click();
  }
  await expect(page.locator("app-knob-row")).toHaveCount(9);
  await page.getByRole("button", { name: "Tuning", exact: true }).click();
  await expect(page.getByText("Where the notes sit")).toBeVisible();

  await expectCleanLayout(page, testInfo, { allow: [".moods"] });
  await expectNoStarvedText(page, testInfo);
  await expectNoOccludedControls(page, testInfo);

  // A slider takes its value where a finger lands, before anybody knows it was a
  // scroll, so there has to be a strip beside every one for a thumb to use.
  const strips = await page.locator("app-knob-row").evaluateAll((rows) =>
    rows.map((row) => {
      const slider = row.querySelector("mat-slider");
      return slider ? slider.getBoundingClientRect().left - row.getBoundingClientRect().left : 0;
    }),
  );
  expect(Math.min(...strips)).toBeGreaterThanOrEqual(44);
});

test("a knob put away still says it was moved", async ({ page }) => {
  await page.goto(STUDIO);
  const movement = page.locator("app-controls .group", { hasText: "Movement" });
  await movement.getByRole("button", { name: "More" }).click();
  await knob(page, "Follow the vowels").press("ArrowRight");
  await movement.getByRole("button", { name: "Less" }).click();
  await expect(movement.getByRole("button", { name: "More" })).toContainText("1 moved");
});

test("a phone on its side can still reach the controls", async ({ page }) => {
  await page.setViewportSize({ width: 780, height: 360 });
  await page.goto(STUDIO);
  // Not turned, only reached: whatever lay over it would take the tap.
  await page.getByRole("button", { name: "Brightness", exact: true }).click({ trial: true });
  await page.evaluate(() => {
    window.scrollTo(0, document.body.scrollHeight);
  });
  await page.getByRole("button", { name: "What was measured" }).click({ trial: true });
});

for (const [held, size] of [
  ["upright", { width: 412, height: 780 }],
  ["on its side", { width: 780, height: 360 }],
] as const) {
  test(`the picture fills a phone ${held}, and back returns to the controls`, async ({ page }, testInfo) => {
    await page.setViewportSize(size);
    await page.goto(STUDIO);
    await page.getByRole("button", { name: "Play", exact: true }).click();
    await expectBackClosesOverlay(page, async () => {
      await page.getByRole("button", { name: "Fill the screen with it" }).click();
      const theatre = page.locator("app-theatre");
      await expect(theatre.getByText("/ 0:24")).toBeVisible();
      await expect.poll(() => theatre.boundingBox()).toEqual({ x: 0, y: 0, ...size });
      await expectCleanLayout(page, testInfo, { root: "app-theatre" });
      // Whatever lay over it would take the tap.
      await theatre.getByRole("slider", { name: "Place in the piece" }).click({ trial: true });
      await theatre.getByRole("button", { name: "Back to the controls" }).click({ trial: true });
    });
    // The music went on through all of it.
    await expect(page.getByRole("button", { name: "Stop", exact: true })).toBeVisible();
  });
}

test("what is kept is there to start from, until it is let go", async ({ page }) => {
  const kept: Kept[] = [{ name: "Evening", settings: "mapping=tonnetz&voices=8", keptAtMs: 1 }];
  await page.route("**/kept", (r) =>
    r.fulfill({ json: (r.request().method() === "POST" ? kept : []) satisfies Kept[] }),
  );
  await page.route("**/kept/1", (r) => r.fulfill({ json: [] satisfies Kept[] }));
  await page.goto(STUDIO);
  await knob(page, "Voices").press("ArrowRight");
  await page.getByRole("button", { name: "Keep", exact: true }).click();
  const dialog = page.getByRole("dialog");
  // A name of its own, so that keeping it cannot write over what it came from.
  await expect(dialog.getByRole("textbox")).toHaveValue("Choir, changed");
  await dialog.getByRole("textbox").fill("Evening");
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/kept"));
  await dialog.getByRole("button", { name: "Keep" }).click();

  expect((await sent).postDataJSON()).toEqual({ name: "Evening", settings: "mapping=tonnetz&voices=8" });
  await expect(page.getByRole("button", { name: /^Evening/ })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Let go of Evening" }).click();
  await expect(page.getByRole("button", { name: /^Evening/ })).toHaveCount(0);
});

test("a link opens at what it says, to compare with what it was", async ({ page }) => {
  const before = encodeURIComponent("mapping=field&pace=0.5");
  await page.goto(`${STUDIO}?mapping=notes&ring=3&before=${before}`);
  await expect(knob(page, "Ring")).toHaveValue("3");
  await expect(length(page)).toHaveText("/ 0:24");
  await page.getByRole("radio", { name: "Before" }).click();
  await expect(length(page)).toHaveText("/ 0:48");
});

test("with no vowels recorded, it says what to do about it", async ({ page }) => {
  await page.route("**/piece?*", (r) =>
    refuse(r, 409, { code: "no_calibration", message: "The music is made from your voice, and there is none yet." }),
  );
  await page.goto(STUDIO);
  await expect(page.getByRole("alert")).toContainText("there is none yet");
  await expect(page.getByRole("link", { name: "Record the vowels" })).toHaveAttribute("href", "/calibrate");
  await expect(page.getByRole("button", { name: "Play" })).toBeDisabled();
});

test("a voice that has no chords says so, and another way still plays", async ({ page }, testInfo) => {
  const message =
    "Chords cannot be played in this voice: it has one clear interval (702¢) between the tonic and the " +
    "octave, and chords are built from two that point different ways.";
  await page.route(/\/piece\?.*tonnetz/, (r) => refuse(r, 422, { code: "unplayable", message }));
  await page.goto(STUDIO);
  await expect(page.getByRole("alert")).toContainText("one clear interval");
  await expectCleanLayout(page, testInfo, { allow: [".moods"] });

  await page.getByRole("button", { name: /^Slow tide/ }).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
});

test("a take with nothing to play says why, legibly on a light page too", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  const { arrangement, ...rest } = piece(new URLSearchParams("mapping=notes"));
  const silent: Piece = { ...rest, arrangement: { ...arrangement, strikes: [] } };
  await page.route("**/piece?*", (r) => r.fulfill({ json: silent }));
  await page.goto(`${STUDIO}?mapping=notes`);
  const why = page.getByText("No vowels were found in this take");
  await expect(why).toBeVisible();
  // The stage is dark whatever the page is, so what is written on it must not be.
  const [red] = (await why.evaluate((el) => getComputedStyle(el).color)).match(/[\d.]+/g) ?? [];
  expect(Number(red)).toBeGreaterThan(180);
});

/** How much of a canvas stands out from the rest of it: a picture, and not a plain ground. */
const lit = (page: Page, selector: string): Promise<number[]> =>
  page.locator(selector).evaluateAll((all) =>
    all.map((canvas) => {
      if (!(canvas instanceof HTMLCanvasElement)) return 0;
      const data = canvas.getContext("2d")?.getImageData(0, 0, canvas.width, canvas.height).data ?? [];
      const light = Array.from({ length: data.length / 4 }, (_, i) =>
        Math.max(data[4 * i] ?? 0, data[4 * i + 1] ?? 0, data[4 * i + 2] ?? 0),
      );
      const ground = [...light].sort((a, b) => a - b)[Math.floor(light.length / 2)] ?? 0;
      return light.filter((l) => l > ground + 80).length / light.length;
    }),
  );

test("the music is drawn, on the stage and on every mood", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
  for (const selector of ["app-stage .picture", "app-stage .overview", "app-mood-picture canvas"]) {
    await expect
      .poll(async () => Math.min(...(await lit(page, selector))), { message: selector })
      .toBeGreaterThan(0.01);
  }
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`what was measured is drawn legibly in ${colorScheme} mode`, async ({ page }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    await page.goto(STUDIO);
    await page.getByRole("button", { name: "What was measured" }).click();
    await page.locator("app-vowel-space canvas").waitFor();
    await expectCanvasLegible(page, testInfo, "app-measured canvas");
    await expectCanvasLegible(page, testInfo, "app-wheel canvas");
    await expectCleanLayout(page, testInfo, { allow: [".moods"] });
    // This speaker's own vowels, for somebody who came by a link and not through the list.
    await expect(page.getByText("Typical adult positions")).toHaveCount(0);
  });
}

test("a chart is drawn again when the colours of the page change", async ({ page }, testInfo) => {
  // Nothing repaints a canvas by itself.
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto(STUDIO);
  await page.getByRole("button", { name: "What was measured" }).click();
  const chart = page.locator("app-voiceprint-chart canvas");
  await chart.waitFor();
  const pixels = (): Promise<string> => chart.evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL());
  const light = await pixels();

  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(pixels).not.toBe(light);
  await expectCanvasLegible(page, testInfo, "app-voiceprint-chart canvas");
});
