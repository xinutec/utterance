import {
  expectBackClosesOverlay,
  expectCanvasLegible,
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
} from "@xinutec/ui-harness";
import type { Page } from "@playwright/test";

import type { Kept, Part, RecordingMeta } from "../src/app/models";
import { OTHER, STUDIO, TAKE, expect, part, refuse, test } from "./mocks";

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

  const asked = page.waitForRequest(/\/part\?.*voices=8/);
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
  await page.route("**/part?*", (r) =>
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
  await page.route(/\/part\?.*tonnetz/, (r) => refuse(r, 422, { code: "unplayable", message }));
  await page.goto(STUDIO);
  await expect(page.getByRole("alert")).toContainText("one clear interval");
  await expectCleanLayout(page, testInfo, { allow: [".moods"] });

  await page.getByRole("button", { name: /^Slow tide/ }).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
});

test("a take with nothing to play says why, legibly on a light page too", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  const { plays, ...rest } = part(new URLSearchParams("mapping=notes"));
  const arrangements = plays.arrangements.map((a) => ({ ...a, strikes: [] }));
  const silent: Part = { ...rest, plays: { ...plays, arrangements } };
  await page.route("**/part?*", (r) => r.fulfill({ json: silent }));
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

/** The parts there are, by name, once there is more than one. */
const row = (page: Page, name: string) => page.locator("app-parts .part", { hasText: name });

/** The take with another over it, as a link. */
const LAYERED = `${STUDIO}?mapping=tonnetz&rounds=5&part=${encodeURIComponent(
  `take=${OTHER.id}&returns=freely&mapping=notes&ring=3.5&level=0.7`,
)}`;

test.describe("parts", () => {
test.beforeEach(async ({ page }) => {
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [TAKE, OTHER] satisfies RecordingMeta[] }));
});

test("another take joins in over the first, and is shaped next", async ({ page }, testInfo) => {
  await page.goto(STUDIO);
  await page.getByRole("button", { name: "Add a take" }).click();
  const sheet = page.locator("app-join-sheet");
  await expect(sheet.getByRole("radio", { name: "High bells" })).toBeChecked();
  await expectCleanLayout(page, testInfo, { root: "app-join-sheet" });
  await sheet.getByRole("button", { name: /humming/ }).click();

  await expect(row(page, "humming")).toContainText("Bells · in its own time");
  await expect(row(page, "humming").getByRole("button", { pressed: true })).toHaveText(/humming/);
  // As its role has it, and nothing about the first has changed.
  await expect(knob(page, "Ring")).toHaveValue("3.5");
  await row(page, TAKE.label).getByRole("button", { name: TAKE.label }).first().click();
  await expect(knob(page, "Voices")).toHaveValue("7");
  // Long enough to go somewhere: five rounds of the first, which are two minutes.
  await expect(length(page)).toHaveText("/ 2:00");
  // The sheet had a place of its own in the history, and is gone from it. The address
  // is what plays all the same.
  await expect(sheet).toHaveCount(0);
  await expect.poll(() => new URL(page.url()).searchParams.getAll("part")).toEqual([
    `take=${OTHER.id}&returns=freely&mapping=notes&ring=3.5&level=0.7`,
  ]);
  await page.reload();
  await expect(row(page, "humming")).toBeVisible();
});

test("a phrase sung over the music comes back where it was sung", async ({ page }, testInfo) => {
  const sung = { ...OTHER, id: "cccccccccccccccc", label: "sung just now" };
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [sung, TAKE] satisfies RecordingMeta[] }));
  await page.route("**/api/recordings?*", (r) => r.fulfill({ json: sung satisfies RecordingMeta }));
  await page.goto(`${STUDIO}?mapping=tonnetz`);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
  await page.getByRole("slider", { name: "Place in the piece" }).fill("500");
  await page.getByRole("button", { name: "Sing over it" }).click();
  const sheet = page.locator("app-join-sheet");
  await sheet.getByRole("radio", { name: "Bass" }).click();
  // It plays, or there would be nothing to sing over.
  await expect(page.getByRole("timer")).toHaveText("0:02");
  await expectCleanLayout(page, testInfo, { root: "app-join-sheet" });
  await sheet.getByRole("button", { name: "Done" }).click();

  await expect(row(page, "sung just now")).toContainText("Flow · every round");
  await expect(page.getByRole("button", { name: "Stop", exact: true })).toBeVisible();
  // From halfway round on, and before it was heard for two seconds.
  const said = (): number => {
    const [part = ""] = new URL(page.url()).searchParams.getAll("part");
    return Number(new URLSearchParams(part).get("at"));
  };
  await expect.poll(said).toBeGreaterThan(0.5);
  expect(said()).toBeLessThan(0.5 + 2 / 24);
});

test("a phrase that did not get through can be sent again", async ({ page }) => {
  let tries = 0;
  await page.route("**/api/recordings?*", (r) => {
    tries += 1;
    return tries === 1 ? r.abort() : r.fulfill({ json: OTHER satisfies RecordingMeta });
  });
  await page.goto(STUDIO);
  await page.getByRole("button", { name: "Sing over it" }).click();
  const sheet = page.locator("app-join-sheet");
  await expect(page.getByRole("timer")).toHaveText("0:01");
  await sheet.getByRole("button", { name: "Done" }).click();
  await expect(sheet.getByRole("alert")).toContainText("The server is not answering");
  await sheet.getByRole("button", { name: "Send it again" }).click();
  await expect(row(page, "humming")).toBeVisible();
});

test("the recordings of all the parts can be heard under the music", async ({ page }) => {
  await page.goto(LAYERED);
  await page.getByRole("button", { name: "Play", exact: true }).click();
  const heard = [TAKE, OTHER].map(({ id }) => page.waitForRequest(`**/api/recordings/${id}/audio`));
  await page.getByRole("slider", { name: "From the music to the recording" }).fill("1");
  await Promise.all(heard);
});

test("a part can be muted, timed and taken out, and all of it taken back", async ({ page }, testInfo) => {
  // Tall enough to have all of it in view: what is off the screen is not checked.
  await page.setViewportSize({ width: 390, height: 2600 });
  await page.goto(LAYERED);
  const bells = row(page, "humming");
  await bells.getByRole("button", { name: /humming/ }).first().click();
  await bells.getByRole("button", { name: "Mute humming" }).click();
  await expect(bells.getByRole("button", { name: "Hear humming" })).toBeVisible();
  await bells.getByRole("radio", { name: "With the first" }).click();
  await expect(bells).toContainText("every round");
  await knob(page, "Joins in").press("End");
  await expect(bells).toContainText("1:58");
  // Or the bubble over its thumb lies across what is above it.
  await knob(page, "Joins in").blur();
  await expectCleanLayout(page, testInfo, { allow: [".moods"] });
  await expectNoOccludedControls(page, testInfo);

  await bells.getByRole("button", { name: "Take out humming" }).click();
  await expect(bells).toHaveCount(0);
  await expectSettings(page, "?mapping=tonnetz");
  await expect(length(page)).toHaveText("/ 0:24");
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(bells.getByRole("button", { name: "Hear humming" })).toBeVisible();
});

test("what has not changed goes on sounding while another part changes", async ({ page }) => {
  // Every performance makes its own waves, two of them here; one that goes on makes none.
  await page.addInitScript(() => {
    const made = { waves: 0 };
    Object.assign(window, { made });
    window.PeriodicWave = class extends PeriodicWave {
      constructor(...given: ConstructorParameters<typeof PeriodicWave>) {
        super(...given);
        made.waves += 1;
      }
    };
  });
  const waves = (): Promise<number> =>
    page.evaluate(() => (window as unknown as { made: { waves: number } }).made.waves);
  await page.goto(LAYERED);
  await page.getByRole("button", { name: "Play", exact: true }).click();
  await expect.poll(waves).toBe(4);

  await row(page, "humming").getByRole("button", { name: /humming/ }).first().click();
  await knob(page, "Ring").press("ArrowRight");
  await expect.poll(waves).toBe(6);
  // Nor does anything begin again for being louder or softer.
  await knob(page, "How loud").press("ArrowRight");
  await page.waitForTimeout(300);
  expect(await waves()).toBe(6);
});

test("a new part comes into sight, below the player that stays where it is", async ({ page }) => {
  const more = Array.from({ length: 3 }, () => LAYERED.split("&part=")[1]);
  await page.goto(`${STUDIO}?mapping=tonnetz&rounds=5&part=${more.join("&part=")}`);
  // Below the rows, so the page is scrolled down to it.
  await page.getByRole("button", { name: "Add a take" }).click();
  await page.locator("app-join-sheet").getByRole("button", { name: /humming/ }).click();
  await expect(page.locator("app-parts .part")).toHaveCount(5);
  const clear = (): Promise<boolean> =>
    page.evaluate(() => {
      const box = (selector: string) => document.querySelector(selector)?.getBoundingClientRect();
      const [part, device] = [box(".part.shaped"), box(".device")];
      return !!part && !!device && part.top >= device.bottom && part.bottom <= window.innerHeight;
    });
  await expect.poll(clear).toBe(true);
});

test("every part has a lane of its own, and a phone has room for eight", async ({ page }, testInfo) => {
  const more = Array.from({ length: 7 }, () => LAYERED.split("&part=")[1]);
  await page.setViewportSize({ width: 390, height: 1900 });
  await page.goto(`${STUDIO}?mapping=tonnetz&rounds=5&part=${more.join("&part=")}`);
  await expect(page.locator("app-parts .part")).toHaveCount(8);
  await expect(page.getByRole("button", { name: "Add a take" })).toBeDisabled();
  await expectCleanLayout(page, testInfo, { allow: [".moods"] });
  const tall = await page.locator("app-stage .overview").evaluate((el) => el.clientHeight);
  expect(tall / 8).toBeGreaterThan(12);
});
});
