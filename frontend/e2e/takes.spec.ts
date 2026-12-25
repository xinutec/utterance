import {
  expectBackClosesOverlay,
  expectCanvasLegible,
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
  expectUpInTheBar,
} from "@xinutec/ui-harness";

import type { Route } from "@playwright/test";

import type { RecordingMeta } from "../src/app/models";
import { STUDIO, TAKE, VOWEL, expect, refuse, test } from "./mocks";

test("with nothing recorded, the first thing offered is the voice", async ({ page }, testInfo) => {
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [] satisfies RecordingMeta[] }));
  await page.goto("/");

  await expect(page.getByRole("link", { name: "Record the vowels" })).toHaveAttribute("href", "/calibrate");
  await expect(page.getByText("Nothing yet.")).toBeVisible();
  await expectCleanLayout(page, testInfo);
  await expectNoStarvedText(page, testInfo);
  await expectNoOccludedControls(page, testInfo);
});

test("nobody is asked for a voice while theirs is on its way", async ({ page }) => {
  const asked: Route[] = [];
  await page.route("**/api/voice", (r) => {
    asked.push(r);
  });
  await page.goto("/");
  await expect.poll(() => asked.length).toBe(1);
  await page.locator("app-take-row").waitFor();
  await expect(page.getByText("First, your voice")).toHaveCount(0);
  for (const request of asked) await request.fallback();
  await expect(page.getByText("Centred on 120 Hz")).toBeVisible();
});

test("with vowels too few to make a voice of, it says to record them", async ({ page }) => {
  await page.route("**/api/voice", (r) =>
    refuse(r, 409, { code: "no_calibration", message: "no vowels yet" }),
  );
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Record the vowels" })).toBeVisible();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the voice is drawn legibly in ${colorScheme} mode`, async ({ page }, testInfo) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/");
    await page.getByText("Centred on 120 Hz, with 6 notes of its own.").waitFor();
    await expectCanvasLegible(page, testInfo, "app-wheel canvas");
  });
}

test("the vowels are kept apart from the takes", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("app-take-row")).toHaveCount(1);

  await page.getByRole("button", { name: /What the voice is made from/ }).click();
  await expect(page.getByRole("link", { name: /steady-ah/ })).toBeVisible();
});

test("a take opens on its own screen", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("link", { name: /brother, take 1/ }).click();
  await expect(page).toHaveURL(new RegExp(STUDIO));
  await expect(page.locator("ui-scaffold h1")).toHaveText("brother, take 1");
  await expectUpInTheBar(page);
  await page.getByRole("button", { name: "takes" }).click();
  await expect(page).toHaveURL(/\/$/);
});

test("the end of a long list is not under the record button", async ({ page }) => {
  const many = Array.from({ length: 14 }, (_, i) => ({ ...TAKE, id: `${i}`.padStart(16, "0"), label: `take ${i + 1}` }));
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [...many, VOWEL] satisfies RecordingMeta[] }));
  await page.goto("/");
  await page.locator("app-take-row").last().waitFor();
  await page.evaluate(() => {
    window.scrollTo(0, document.body.scrollHeight);
  });
  // Only reached: whatever lay over them would take the tap.
  await page.getByRole("button", { name: "More for take 14" }).click({ trial: true });
  await page.getByRole("button", { name: "What the voice is made from" }).click({ trial: true });
});

test("recording makes a take and opens it", async ({ page }) => {
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().includes("/api/recordings"));
  await page.route("**/api/recordings?*", (r) => r.fulfill({ json: TAKE }));
  await page.goto("/");
  await page.getByRole("button", { name: "Record", exact: true }).click();
  await expect(page.getByRole("timer")).toHaveText(/^0:0[1-9]$/);
  await page.getByRole("button", { name: "Done" }).click();

  const request = await sent;
  expect(new URL(request.url()).searchParams.get("role")).toBe("material");
  const wav = request.postDataBuffer();
  expect(wav?.subarray(0, 4).toString()).toBe("RIFF");
  // A second of sound at least, and not a header with nothing after it.
  expect(wav?.length ?? 0).toBeGreaterThan(44_100);
  await expect(page).toHaveURL(new RegExp(STUDIO));
});

test("the recording sheet lays out cleanly, and back closes it", async ({ page }, testInfo) => {
  await page.goto("/");
  await expectBackClosesOverlay(page, async () => {
    await page.getByRole("button", { name: "Record", exact: true }).click();
    await page.getByRole("timer").waitFor();
    await expectCleanLayout(page, testInfo, { root: "app-record-sheet" });
  });
});

test("a refused microphone says so, and can be tried again", async ({ page }) => {
  await page.addInitScript(() => {
    navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException("no", "NotAllowedError"));
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Record", exact: true }).click();
  await expect(page.locator("app-record-sheet").getByRole("alert")).toContainText("microphone");
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
});

test("a file is sent as it is, and opens", async ({ page }) => {
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().includes("/api/recordings"));
  await page.route("**/api/recordings?*", (r) => r.fulfill({ json: TAKE }));
  await page.goto("/");
  await page.locator('input[type="file"]').setInputFiles("e2e/silence.wav");

  expect(new URL((await sent).url()).searchParams.get("label")).toBe("silence");
  await expect(page).toHaveURL(new RegExp(STUDIO));
});

test("a take deleted by mistake comes back, and the server never hears of it", async ({ page }) => {
  const deletes: string[] = [];
  page.on("request", (r) => {
    if (r.method() === "DELETE") deletes.push(r.url());
  });
  await page.goto("/");
  await page.getByRole("button", { name: "More for brother, take 1" }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await expect(page.locator("app-take-row")).toHaveCount(0);
  await page.getByRole("button", { name: "Undo" }).click();

  await expect(page.locator("app-take-row")).toHaveCount(1);
  expect(deletes).toEqual([]);
});

test("a delete left alone reaches the server when the bar closes", async ({ page }) => {
  await page.clock.install();
  await page.goto("/");
  await page.getByRole("button", { name: "More for brother, take 1" }).click();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await page.getByRole("button", { name: "Undo" }).waitFor();
  const deleted = page.waitForRequest((r) => r.method() === "DELETE");
  await page.clock.runFor(7_000);

  expect((await deleted).url()).toContain(TAKE.id);
});
