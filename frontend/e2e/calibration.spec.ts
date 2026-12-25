import {
  expectCleanLayout,
  expectNoOccludedControls,
  expectNoStarvedText,
  expectUpInTheBar,
} from "@xinutec/ui-harness";

import type { RecordingMeta } from "../src/app/models";
import { VOWEL, expect, test } from "./mocks";

/** Read while standing at a microphone: an instruction in the way of the button costs a take. */

test("the step with the most to say still lays out cleanly", async ({ page }, testInfo) => {
  await page.goto("/calibrate");
  await expectUpInTheBar(page);
  await page.getByRole("button", { name: "Talk normally" }).click();
  await page.getByText("Talk about anything for about a minute.").waitFor();
  await expectCleanLayout(page, testInfo);
  await expectNoStarvedText(page, testInfo);
  await expectNoOccludedControls(page, testInfo);
});

test("a step is recorded under its own name, and says whether it will do", async ({ page }, testInfo) => {
  await page.route("**/api/recordings", (r) => r.fulfill({ json: [] satisfies RecordingMeta[] }));
  await page.route("**/api/recordings?*", (r) => r.fulfill({ json: VOWEL }));
  await page.goto("/calibrate");
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().includes("/api/recordings"));
  await page.getByRole("button", { name: "Record" }).click();
  await expect(page.getByRole("timer")).toHaveText(/^0:0[1-9]$/);
  await expectCleanLayout(page, testInfo);
  await page.getByRole("button", { name: "Done" }).click();

  const { searchParams } = new URL((await sent).url());
  expect(Object.fromEntries(searchParams)).toEqual({ label: "steady-ah", role: "calibration" });
  await expect(page.getByRole("status")).toContainText("That one works.");
});
