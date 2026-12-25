import { Routes } from "@angular/router";

import { Calibration } from "./features/calibration/calibration";
import { Studio } from "./features/studio/studio";
import { Takes } from "./features/takes/takes";

export const routes: Routes = [
  { path: "", component: Takes },
  { path: "take/:id", component: Studio, data: { up: { path: "/", label: "takes" } } },
  { path: "calibrate", component: Calibration, data: { up: { path: "/", label: "takes" } } },
  // Anything else is a stale link or a typo.
  { path: "**", redirectTo: "" },
];
