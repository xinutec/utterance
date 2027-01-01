import {
  expectBackClosesOverlay,
  expectCanvasLegible,
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
  swipeUp,
} from "@xinutec/ui-harness";
import type { Locator, Page } from "@playwright/test";

import type { Kept, Part, RecordingMeta } from "../src/app/models";
import { OTHER, STUDIO, TAKE, WHOLE_TABLE, expect, part, refuse, test } from "./mocks";

/** The address says what is playing: these settings, a moment after they are chosen. */
const expectSettings = (page: Page, settings: string): Promise<void> =>
  expect.poll(() => decodeURIComponent(new URL(page.url()).search)).toBe(settings);

/** The dot of a part lies on the mood it is playing, whose name is beside it. */
const UNDER_A_DOT = [".mark"];

const knob = (page: Page, name: string) => page.getByRole("slider", { name, exact: true });

/** From the music alone to the recording alone. */
const blend = (page: Page) => page.getByRole("slider", { name: "From the music to the recording" });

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

  await expectCleanLayout(page, testInfo);
  await expectNoStarvedText(page, testInfo);
  await expectNoOccludedControls(page, testInfo, undefined, UNDER_A_DOT);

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
      // And no room kept for the scrollbar of the page behind, which this browser never shows.
      await expect(page.locator("html")).toHaveCSS("overflow-y", "hidden");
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

test("how much of the recording is heard is in the address, and nothing the music is made again for", async ({ page }) => {
  await page.goto(STUDIO);
  await expectSettings(page, "?mapping=tonnetz&voices=7");
  await expect(blend(page)).toHaveValue("0");
  const made: string[] = [];
  page.on("request", (r) => {
    if (r.url().includes("/part?")) made.push(r.url());
  });
  await blend(page).fill("0.4");
  await expectSettings(page, "?mapping=tonnetz&voices=7&blend=0.4");
  expect(made).toEqual([]);
  // It is the same piece, so there is no before to tell it from.
  await expect(page.getByRole("radio", { name: "Before" })).toBeDisabled();

  await page.reload();
  await expect(blend(page)).toHaveValue("0.4");
  const heard = page.waitForRequest(`**/api/recordings/${TAKE.id}/sound`);
  await page.getByRole("button", { name: "Play", exact: true }).click();
  await heard;
  expect(made.filter((url) => url.includes("blend"))).toEqual([]);

  await blend(page).fill("0");
  await expectSettings(page, "?mapping=tonnetz&voices=7");
});

test("a copied link has all that is heard in it, and what that is compared with", async ({ page }) => {
  // Written down here and not on the clipboard, which belongs to whoever runs this.
  await page.addInitScript(() => {
    document.execCommand = (): boolean => {
      const { value } = document.querySelector<HTMLTextAreaElement>("textarea[aria-hidden]") ?? { value: "" };
      document.documentElement.dataset["copied"] = value;
      return true;
    };
  });
  await page.goto(`${STUDIO}?mapping=tonnetz&voices=7&blend=0.4`);
  await expect(blend(page)).toHaveValue("0.4");
  await knob(page, "Voices").press("ArrowRight");
  await page.getByRole("button", { name: "More for this take" }).click();
  await page.getByRole("menuitem", { name: "Copy a link to it" }).click();
  await expect(page.getByText("Link copied")).toBeVisible();

  const { pathname, searchParams } = new URL((await page.locator("html").getAttribute("data-copied")) ?? "");
  expect(pathname).toBe(STUDIO);
  expect(Object.fromEntries(searchParams)).toEqual({
    mapping: "tonnetz",
    voices: "8",
    blend: "0.4",
    before: "mapping=tonnetz&voices=7",
  });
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
  await expectCleanLayout(page, testInfo);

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

test("the music is drawn, and the ground of the map", async ({ page }) => {
  await page.goto(STUDIO);
  await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
  for (const selector of ["app-stage .picture", "app-stage .overview", "app-map-pad .ground"]) {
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
    await expectCleanLayout(page, testInfo);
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

/** Pull something to a place on the map, as shares of the way across it and up. */
async function pull(what: Locator, [right, up]: readonly [number, number]): Promise<void> {
  const page = what.page();
  // Which waits for it to lie still.
  await what.hover();
  const map = await page.locator("app-map-pad .places").last().boundingBox();
  if (!map) throw new Error("there is no map");
  await page.mouse.down();
  await page.mouse.move(map.x + right * map.width, map.y + (1 - up) * map.height, { steps: 8 });
  await page.mouse.up();
}

/** Where on the map a part is said to be, in words for somebody who cannot see it. */
const dot = (page: Page, name: string) => page.locator("app-map-pad").getByRole("button", { name: new RegExp(`^${name}:`) });

test.describe("the map", () => {
  test("a dot is pulled to where it should sound like, and the sliders go along", async ({ page }) => {
    await page.goto(STUDIO);
    await expect(page.getByText("Choir: chords that breathe with the voice")).toBeVisible();
    await expect(page.locator("app-map-pad .way")).toHaveCount(0);

    const asked = page.waitForRequest(/\/part\?.*pace=/);
    await pull(page.locator("app-map-pad .dot"), [0.9, 0.85]);
    await asked;
    await expect(dot(page, TAKE.label)).toHaveAccessibleName(/90% bright, 85% lively/);
    // Up is quicker, and to the right brighter.
    await expect.poll(async () => Number(await knob(page, "Pace").inputValue())).toBeGreaterThan(1);
    expect(Number(await knob(page, "Brightness").inputValue())).toBeGreaterThan(0);
    await expect(page.getByText(/^(Between|By) /)).toBeVisible();
    // Where it came from is still to be seen, and one step away however far it went.
    await expect(page.locator("app-map-pad .way")).toBeVisible();
    await page.getByRole("button", { name: "Undo" }).click();
    await expectSettings(page, "?mapping=tonnetz&voices=7");
    await expect(page.locator("app-map-pad .way")).toHaveCount(0);
  });

  test("the address keeps up with a finger, and is not written at every move of it", async ({ page }) => {
    // Written more often than some ten times a second, a browser lets go of it.
    await page.addInitScript(() => {
      const write = history.replaceState.bind(history);
      history.replaceState = (...args): void => {
        document.documentElement.dataset["wrote"] = String(1 + Number(document.documentElement.dataset["wrote"] ?? 0));
        write(...args);
      };
    });
    const wrote = async (): Promise<number> => Number(await page.locator("html").getAttribute("data-wrote"));
    await page.goto(STUDIO);
    await expectSettings(page, "?mapping=tonnetz&voices=7");
    const [own, map] = [page.locator("app-map-pad .dot"), await page.locator("app-map-pad .places").boundingBox()];
    if (!map) throw new Error("there is no map");
    await own.hover();
    await page.mouse.down();
    const [before, start] = [await wrote(), Date.now()];
    for (let i = 0; i < 60; i++) await page.mouse.move(map.x + map.width * (0.2 + i / 100), map.y + map.height / 2);
    const seconds = (Date.now() - start) / 1000;
    expect((await wrote()) - before).toBeLessThan(2 + 3 * seconds);
    await page.mouse.move(map.x, map.y + map.height);
    await page.mouse.up();
    await expect(own).toHaveAccessibleName(/ 0% bright, 0% lively/);
    const slow = await knob(page, "Pace").inputValue();
    await expect.poll(() => new URL(page.url()).searchParams.get("pace")).toBe(slow);
  });

  test("a path that is drawn is how it goes from then on, until it is to stay", async ({ page }, testInfo) => {
    await page.goto(`${STUDIO}?mapping=tonnetz&voices=7&pace=2`);
    await expect(length(page)).toHaveText("/ 0:12");
    await page.getByRole("button", { name: "Draw a path" }).click();
    await expect(page.getByRole("button", { name: "Stop", exact: true })).toBeVisible();
    const own = page.locator("app-map-pad .dot");
    await own.hover();
    const map = await page.locator("app-map-pad .places").boundingBox();
    if (!map) throw new Error("there is no map");
    await page.mouse.down();
    for (let i = 0; i <= 20; i++) {
      await page.mouse.move(map.x + map.width * (0.1 + 0.04 * i), map.y + map.height * (0.9 - 0.04 * i));
      await page.waitForTimeout(60);
    }
    await page.mouse.up();
    await page.getByRole("button", { name: "Done", exact: true }).click();

    const path = (): string => new URL(page.url()).searchParams.get("path") ?? "";
    await expect.poll(path).toMatch(/^0\.\d+\.\d+_.*\.900\.900$/);
    expect(path().split("_").length).toBeLessThan(20);
    await page.getByRole("button", { name: "Spread it out" }).click();
    await expect.poll(path).toMatch(/_1000\.900\.900$/);
    await expect(page.getByRole("button", { name: "Spread it out" })).toHaveCount(0);
    // Made from what there was before, and a step or two away from it.
    expect(new URL(page.url()).searchParams.get("voices")).toBe("7");
    await expect(page.locator("app-map-pad .path polyline")).toHaveCount(1);
    await expectCleanLayout(page, testInfo);
    // The dot and the sliders go along by themselves, and the ones that do are nobody's to turn.
    const [place, tone] = [() => own.getAttribute("aria-label"), () => knob(page, "Brightness").inputValue()];
    const clock = page.getByRole("slider", { name: "Place in the piece" });
    await page.getByRole("button", { name: "Stop", exact: true }).click();
    await clock.fill("1000");
    await expect.poll(place).toMatch(/90% bright, 90% lively/);
    const end = await tone();
    await clock.fill("0");
    await expect.poll(place).not.toMatch(/90% bright, 90% lively/);
    await expect.poll(tone).not.toBe(end);
    await expect(knob(page, "Brightness")).toBeDisabled();
    await expect(knob(page, "Tuning")).toBeEnabled();

    await page.reload();
    await expect(page.locator("app-map-pad .path polyline")).toHaveCount(1);
    await page.getByRole("button", { name: "Stay here" }).click();
    await expect.poll(path).toBe("");
    await expect(knob(page, "Brightness")).toBeEnabled();
    await page.getByRole("button", { name: "Undo" }).click();
    await expect.poll(path).not.toBe("");
  });

  test("somebody who goes on drawing makes the piece longer", async ({ page }) => {
    await page.goto(`${STUDIO}?mapping=tonnetz&pace=2`);
    await page.getByRole("button", { name: "Draw a path" }).click();
    const own = page.locator("app-map-pad .dot");
    await pull(own, [0.3, 0.9]);
    await page.getByRole("slider", { name: "Place in the piece" }).fill("930");
    // Once round, and a bit of the next.
    await expect(page.locator("app-transport .clock")).toHaveText(/0:0[2-6] \//, { timeout: 15_000 });
    await pull(own, [0.9, 0.3]);
    await page.getByRole("button", { name: "Done", exact: true }).click();
    await expect.poll(() => new URL(page.url()).searchParams.get("rounds")).toBe("2");
    await expect(knob(page, "Length")).toHaveValue("2");
  });

  test("a path that went nowhere is none", async ({ page }) => {
    await page.goto(STUDIO);
    await page.getByRole("button", { name: "Draw a path" }).click();
    await page.getByRole("button", { name: "Done", exact: true }).click();
    await expect(page.getByRole("button", { name: "Draw a path" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Undo" })).toBeDisabled();
    await expectSettings(page, "?mapping=tonnetz&voices=7");
  });

  test("a slider moves the dot", async ({ page }) => {
    await page.goto(STUDIO);
    const place = async (): Promise<string> => (await dot(page, TAKE.label).getAttribute("aria-label")) ?? "";
    await expect.poll(place).toContain("bright");
    const before = await place();
    await knob(page, "Brightness").press("End");
    await expect.poll(place).not.toBe(before);
    const [was, is] = [before, await place()].map((words) => Number(/(\d+)% bright/.exec(words)?.[1]));
    expect(is).toBeGreaterThan(was ?? 100);
  });

  test("a finger beside the dot scrolls the page, and one on it moves the sound", async ({ page }) => {
    await page.goto(STUDIO);
    await expect(page.getByRole("button", { name: "Play" })).toBeEnabled();
    const scrolled = (): Promise<number> => page.evaluate(() => window.scrollY);
    const own = page.locator("app-map-pad .dot");
    await own.hover();
    const [land, puck] = [await page.locator("app-map-pad .land").boundingBox(), await own.boundingBox()];
    if (!land || !puck) throw new Error("no map");
    await swipeUp(page, { x: puck.x + 24, from: puck.y + 24, to: puck.y - 60 });
    await expect.poll(() => page.url()).toContain("pace=");
    expect(await scrolled()).toBe(0);

    await page.getByRole("button", { name: "Undo" }).click();
    await swipeUp(page, { x: land.x + 30, from: land.y + 200, to: land.y });
    await expect.poll(scrolled).toBeGreaterThan(50);
    await expectSettings(page, "?mapping=tonnetz&voices=7");
  });

  for (const width of [412, 360]) {
    test(`every mood there is can be picked by its name at ${width}`, async ({ page }, testInfo) => {
      await page.route("**/api/controls", (r) => r.fulfill({ json: WHOLE_TABLE }));
      await page.setViewportSize({ width, height: 915 });
      await page.goto(STUDIO);
      // None lies on another, nor on the edge, and none under the dot.
      const clean = async (root: string): Promise<void> => {
        const names = page.locator(`${root} .name`);
        await expect(names).toHaveCount(WHOLE_TABLE.moods.length);
        await expectCleanLayout(page, testInfo, { root });
        const covered = await names.evaluateAll((all) =>
          all.flatMap((name) => {
            const { left, top, width: wide, height } = name.getBoundingClientRect();
            const hit = document.elementFromPoint(left + wide / 2, top + height / 2);
            return hit === name ? [] : [name.textContent];
          }),
        );
        expect(covered).toEqual([]);
      };
      await clean("app-landscape app-map-pad");
      const last = WHOLE_TABLE.moods.at(-1)?.name ?? "";
      const mood = page.locator("app-landscape").getByRole("button", { name: last, exact: true });
      await mood.locator(".name").click();
      await expect(mood).toHaveAttribute("aria-pressed", "true");

      await page.getByRole("button", { name: "Fill the screen with it" }).click();
      await page.getByRole("button", { name: "Move the sound with a finger" }).click();
      await clean("app-theatre app-map-pad");
    });
  }

  test("the arrow keys move it as well", async ({ page }) => {
    await page.goto(STUDIO);
    const own = dot(page, TAKE.label);
    await own.press("Shift+ArrowUp");
    await own.press("Shift+ArrowUp");
    await expect.poll(async () => Number(await knob(page, "Pace").inputValue())).toBeGreaterThan(1);
  });

  test("with the screen to itself, a finger anywhere on it is enough", async ({ page }, testInfo) => {
    await page.goto(STUDIO);
    await page.getByRole("button", { name: "Fill the screen with it" }).click();
    const theatre = page.locator("app-theatre");
    await expect(theatre.locator("app-map-pad")).toHaveCount(0);
    await theatre.getByRole("button", { name: "Move the sound with a finger" }).click();
    await expect(theatre.locator("app-map-pad .ground")).toHaveCSS("touch-action", "none");
    await expectCleanLayout(page, testInfo, { root: "app-theatre" });
    // Beside the dot, which comes along under it.
    const places = await theatre.locator(".places").boundingBox();
    if (!places) throw new Error("there is no map");
    const up = (share: number): number => places.y + (1 - share) * places.height;
    await swipeUp(page, { x: places.x + 0.2 * places.width, from: up(0.3), to: up(0.9) });
    await expect(theatre.locator(".dot")).toHaveAccessibleName(/20% bright, 90% lively/);
    await page.setViewportSize({ width: 780, height: 360 });
    await expectCleanLayout(page, testInfo, { root: "app-theatre" });
  });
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
    // Without the second before it hums, and the one after.
    `take=${OTHER.id}&returns=freely&mapping=notes&ring=3.5&trim=1_6&level=0.7`,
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
  // From halfway round on, and before it was heard for two seconds: a second later than the
  // microphone opened, which is when the voice came.
  const said = (): number => {
    const [part = ""] = new URL(page.url()).searchParams.getAll("part");
    return Number(new URLSearchParams(part).get("at"));
  };
  await expect.poll(said).toBeGreaterThan(0.5 + 1 / 24);
  expect(said()).toBeLessThan(0.5 + 3 / 24);
});

test("a phrase is put where it was sung, however busy the page was as the microphone opened", async ({ page }) => {
  const sung = { ...OTHER, id: "cccccccccccccccc", label: "sung just now", voice: { fromS: 0, toS: 7 } };
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [sung, TAKE] satisfies RecordingMeta[] }));
  let sent: Buffer = Buffer.alloc(0);
  await page.route("**/api/recordings?*", (r) => {
    sent = r.request().postDataBuffer() ?? sent;
    return r.fulfill({ json: sung satisfies RecordingMeta });
  });
  // A bell every two seconds and nothing else, and a singer who sings them as they come: the
  // microphone is where the music goes. The page hangs as soon as it has one.
  await page.route("**/api/recordings/*/part?*", (r) => {
    const bells = part(new URL(r.request().url()).searchParams);
    for (const plays of bells.plays.arrangements) plays.bursts = [];
    return r.fulfill({ json: bells });
  });
  await page.addInitScript(() => {
    let singer: MediaStreamAudioDestinationNode | null = null;
    const connect = Reflect.get(AudioNode.prototype, "connect") as (...to: unknown[]) => unknown;
    Reflect.set(AudioNode.prototype, "connect", function (this: AudioNode, ...to: unknown[]): unknown {
      const out = to[0] === this.context.destination;
      if (out && !(this instanceof AudioWorkletNode) && this.context instanceof AudioContext) {
        singer ??= this.context.createMediaStreamDestination();
        if (singer.context === this.context) connect.call(this, singer);
      }
      const connected = connect.apply(this, to);
      if (out && this instanceof AudioWorkletNode) {
        const until = performance.now() + 350;
        while (performance.now() < until);
      }
      return connected;
    });
    navigator.mediaDevices.getUserMedia = () => Promise.resolve(singer?.stream ?? new MediaStream());
  });
  await page.goto(`${STUDIO}?mapping=notes`);
  await page.getByRole("button", { name: "Play", exact: true }).click();
  await page.getByRole("button", { name: "Sing over it" }).click();
  await expect(page.getByRole("timer")).toHaveText("0:04", { timeout: 15_000 });
  await page.locator("app-join-sheet").getByRole("button", { name: "Done" }).click();
  await expect(row(page, "sung just now")).toBeVisible();

  // The first bell in what was recorded, after the first second: where it is suddenly loud.
  const rate = sent.readUInt32LE(24);
  const loud = (ms: number): number =>
    Math.max(...Array.from({ length: Math.round(rate / 200) }, (_, i) => Math.abs(sent.readInt16LE(44 + 2 * (Math.round((ms * rate) / 1000) + i)))));
  const bell = Array.from({ length: 500 }, (_, i) => 1000 + 5 * i).find((ms) => loud(ms) > 4 * loud(ms - 15) + 300) ?? NaN;
  const joins = new URLSearchParams(new URL(page.url()).searchParams.get("part") ?? "");
  const off = (Number(joins.get("at")) * 24 + bell / 1000) % 2;
  // Two seconds late is not late at all. What is left is the delay of the loudspeaker.
  expect(Math.min(off, 2 - off)).toBeLessThan(0.1);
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
  const heard = [TAKE, OTHER].map(({ id }) => page.waitForRequest(`**/api/recordings/${id}/sound`));
  await blend(page).fill("1");
  await Promise.all(heard);
});

test("every part is a dot of its own, and the one pulled is the one shaped", async ({ page }) => {
  await page.goto(LAYERED);
  await expect(page.locator("app-map-pad .dot")).toHaveCount(2);
  await pull(page.locator("app-map-pad .dot:not(.shaped)"), [0.15, 0.2]);
  await expect(dot(page, "humming")).toHaveAccessibleName(/15% bright, 20% lively/);
  await expect(row(page, "humming").getByRole("button", { pressed: true })).toHaveText(/humming/);
  // Down there bells ring long. The first part has not changed.
  await expect.poll(async () => Number(await knob(page, "Ring").inputValue())).toBeGreaterThan(3.5);
  await expect.poll(() => new URL(page.url()).searchParams.get("pace")).toBeNull();
});

test("a second finger does not take the dot from under the first", async ({ page }) => {
  await page.goto(LAYERED);
  const [first, second] = [page.locator("app-map-pad .dot").nth(0), page.locator("app-map-pad .dot").nth(1)];
  await first.hover();
  await second.hover();
  const [a, b, map] = [await first.boundingBox(), await second.boundingBox(), await page.locator("app-map-pad .places").boundingBox()];
  if (!a || !b || !map) throw new Error("there is no map");
  const one = { x: a.x + a.width / 2, y: a.y + a.height / 2, id: 1 };
  const two = { x: b.x + b.width / 2, y: b.y + b.height / 2, id: 2 };
  const there = { x: map.x + 0.9 * map.width, y: map.y + 0.1 * map.height, id: 1 };
  const touch = await page.context().newCDPSession(page);
  const before = await second.getAttribute("aria-label");
  await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [one] });
  await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [one, two] });
  await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [there, two] });
  await expect(first).toHaveAccessibleName(/90% bright, 90% lively/);
  await expect(second).toHaveAccessibleName(before ?? "");
  // And goes on when the other is lifted, which is a finger that is there no longer.
  await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [there] });
  await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ ...there, x: map.x + 0.5 * map.width }] });
  await expect(first).toHaveAccessibleName(/50% bright, 90% lively/);
  await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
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
  await expectCleanLayout(page, testInfo);
  await expectNoOccludedControls(page, testInfo, undefined, UNDER_A_DOT);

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
  await expectCleanLayout(page, testInfo);
  const tall = await page.locator("app-stage .overview").evaluate((el) => el.clientHeight);
  expect(tall / 8).toBeGreaterThan(12);
});
});

test("what is saved is what is heard, whole or in parts", async ({ page }) => {
  await page.goto(`${STUDIO}?mapping=tonnetz&voices=7&beat=1&blend=0.4`);
  await expect(blend(page)).toHaveValue("0.4");
  await page.getByRole("button", { name: "More for this take" }).click();
  const where = async (name: string): Promise<string> =>
    (await page.getByRole("menuitem", { name }).getAttribute("href")) ?? "";
  expect(await where("Download this piece")).toBe(
    `/api/recordings/${TAKE.id}/render?mapping=tonnetz&voices=7&blend=0.4`,
  );
  expect(await where("Download it in parts")).toBe(`/api/recordings/${TAKE.id}/parts?mapping=tonnetz&voices=7`);
});

test.describe("trimming", () => {
  /** Nobody sings at once, or stops the microphone with the last note. */
  const LATE: RecordingMeta = { ...TAKE, voice: { fromS: 0.42, toS: 27.33 } };
  test.beforeEach(async ({ page }) => {
    await page.route("**/api/recordings", (r) => r.fulfill({ json: [LATE, OTHER] satisfies RecordingMeta[] }));
  });

  test("a take nobody has opened yet begins with its voice, and a link as it says", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("link", { name: TAKE.label }).click();
    await expectSettings(page, "?mapping=tonnetz&voices=7&trim=0.42_27.33");
    await expect(length(page)).toHaveText("/ 0:26");
    await page.goto(`${STUDIO}?mapping=field`);
    await expect(length(page)).toHaveText("/ 0:24");
    await expectSettings(page, "?mapping=field");
  });

  /** Open it on the page with these settings, or on the one there is. */
  const open = async (page: Page, settings: string | null = ""): Promise<Locator> => {
    if (settings !== null) await page.goto(`${STUDIO}${settings}`);
    await page.getByRole("button", { name: "More for this take" }).click();
    await page.getByRole("menuitem", { name: "Trim the recording" }).click();
    return page.locator("app-trim-dialog");
  };

  const edge = (dialog: Locator, name: "begins" | "ends"): Locator =>
    dialog.getByRole("slider", { name: `Where it ${name}` });

  test("a stretch of a take is played instead of all of it, until that is taken back", async ({ page }, testInfo) => {
    let dialog = await open(page, "?mapping=tonnetz&voices=7");
    await expect(length(page)).toHaveText("/ 0:24");
    // To begin with, all but what is before the voice and after it.
    await expect(edge(dialog, "begins")).toHaveValue("0.4");
    await expect(edge(dialog, "ends")).toHaveValue("27.4");
    await expect(edge(dialog, "ends")).toBeEnabled();
    await edge(dialog, "begins").fill("2.5");
    await edge(dialog, "ends").fill("12.5");
    await expect(edge(dialog, "ends")).toHaveAttribute("aria-valuetext", "0:12.5");
    await expect(dialog).toContainText("0:10.0 of 0:28.4");
    await expectCleanLayout(page, testInfo, { root: "app-trim-dialog" });
    await dialog.getByRole("button", { name: "Trim" }).click();
    await expect(dialog).toHaveCount(0);
    await expectSettings(page, "?mapping=tonnetz&voices=7&trim=2.5_12.5");
    await expect(length(page)).toHaveText("/ 0:10");

    // Once more, it is where it was left. And from end to end is all of it again.
    dialog = await open(page, null);
    await expect(edge(dialog, "begins")).toHaveValue("2.5");
    await expect(edge(dialog, "ends")).toHaveValue("12.5");
    await expect(dialog.getByRole("button", { name: "Trim" })).toBeDisabled();
    await edge(dialog, "begins").fill("0");
    await edge(dialog, "ends").fill("28.4");
    await dialog.getByRole("button", { name: "Trim" }).click();
    await expectSettings(page, "?mapping=tonnetz&voices=7");
    await expect(length(page)).toHaveText("/ 0:24");
    await page.getByRole("button", { name: "Undo" }).click();
    await expectSettings(page, "?mapping=tonnetz&voices=7&trim=2.5_12.5");
  });

  test("every part has a stretch of its own", async ({ page }, testInfo) => {
    await page.goto(LAYERED);
    await row(page, "humming").getByRole("button", { name: /^humming/ }).click();
    await expectCleanLayout(page, testInfo);
    await page.locator("app-parts").getByRole("button", { name: "Trim the recording" }).click();
    const dialog = page.locator("app-trim-dialog");
    await expect(edge(dialog, "ends")).toHaveValue("6");
    await edge(dialog, "ends").fill("4");
    await dialog.getByRole("button", { name: "Trim" }).click();
    await expect
      .poll(() => new URLSearchParams(new URL(page.url()).searchParams.get("part") ?? "").get("trim"))
      .toBe("1_4");
    expect(new URL(page.url()).searchParams.get("trim")).toBeNull();
  });

  test("what is left can be listened to, and the piece behind it is silent", async ({ page }) => {
    const dialog = await open(page);
    await dialog.getByRole("slider", { name: "Where it ends" }).fill("1.5");
    await dialog.getByRole("button", { name: "Listen" }).click();
    await expect(dialog.getByRole("button", { name: "Stop" })).toBeVisible();
    // It stops by itself where it is cut.
    await expect(dialog.getByRole("button", { name: "Listen" })).toBeVisible();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(page.getByRole("button", { name: "Play", exact: true })).toBeVisible();
  });

  test("what is kept follows the finger, before it lets go", async ({ page }) => {
    const dialog = await open(page);
    const handle = edge(dialog, "ends");
    await expect(handle).toBeEnabled();
    await handle.fill("10");
    const shown = dialog.locator(".said span").last();
    await expect(shown).toHaveText("0:10.0");
    // It grows as it opens, and nobody takes hold of it before it is there.
    await page.evaluate(() => Promise.allSettled(document.getAnimations().map((animation) => animation.finished)));
    const track = (await dialog.locator("mat-slider").boundingBox()) ?? { x: 0, y: 0, width: 0, height: 0 };
    const at = (share: number): [number, number] => [track.x + share * track.width, track.y + track.height / 2];
    await page.mouse.move(...at(10 / 28.4));
    await page.mouse.down();
    for (const share of [0.5, 0.7]) {
      await page.mouse.move(...at(share), { steps: 3 });
      await expect.poll(async () => `0:${Number(await handle.inputValue()).toFixed(1)}`).toBe(await shown.innerText());
      expect(Number(await handle.inputValue()) / 28.4).toBeCloseTo(share, 1);
    }
    const held = await shown.innerText();
    await page.mouse.up();
    await expect(shown).toHaveText(held);
  });

  test("stopped before the sound could start, it stays silent", async ({ page }) => {
    // A phone takes a while to get its loudspeaker going.
    await page.addInitScript(() => {
      window.AudioContext = class extends AudioContext {
        override async resume(): Promise<void> {
          await new Promise((ready) => setTimeout(ready, 400));
          document.body.dataset["ready"] = "yes";
          return super.resume();
        }
      };
      window.AudioBufferSourceNode = class extends AudioBufferSourceNode {
        override start(...from: [when?: number, offset?: number, duration?: number]): void {
          document.body.dataset["sounded"] = "yes";
          super.start(...from);
        }
      };
    });
    const dialog = await open(page);
    await dialog.getByRole("button", { name: "Listen" }).click();
    await dialog.getByRole("button", { name: "Stop" }).click();
    await expect(page.locator("body")).toHaveAttribute("data-ready", "yes");
    // Time for it to have started, had it been going to.
    await page.waitForTimeout(200);
    await expect(page.locator("body")).not.toHaveAttribute("data-sounded");
    // And asked for again, it sounds.
    await dialog.getByRole("button", { name: "Listen" }).click();
    await expect(page.locator("body")).toHaveAttribute("data-sounded", "yes");
  });

  test("too little to make music of cannot be chosen", async ({ page }) => {
    const dialog = await open(page, "?mapping=field");
    const trim = dialog.getByRole("button", { name: "Trim" });
    await expect(trim).toBeEnabled();
    await edge(dialog, "ends").fill("0.9");
    await expect(trim).toBeDisabled();
    await edge(dialog, "ends").fill("1.5");
    await expect(trim).toBeEnabled();
  });

  test("a recording that does not come says so", async ({ page }) => {
    await page.route("**/api/recordings/*/sound", (r) => r.abort());
    const dialog = await open(page);
    await expect(dialog.getByRole("alert")).toContainText("The server is not answering");
    await expect(dialog.getByRole("button", { name: "Trim" })).toBeDisabled();
  });
});

test("a take keeps its name when renaming it is called off", async ({ page }) => {
  const sent: string[] = [];
  await page.route(`**/api/recordings/${TAKE.id}`, (r) => {
    sent.push(r.request().postData() ?? "");
    return r.fulfill({ json: TAKE satisfies RecordingMeta });
  });
  await page.goto(STUDIO);
  const rename = async (button: string): Promise<void> => {
    await page.getByRole("button", { name: "More for this take" }).click();
    await page.getByRole("menuitem", { name: "Rename the take" }).click();
    await page.getByRole("dialog").getByRole("button", { name: button }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  };
  await rename("Cancel");
  await rename("Rename");
  await expect.poll(() => sent).toEqual([JSON.stringify({ label: TAKE.label })]);
});
