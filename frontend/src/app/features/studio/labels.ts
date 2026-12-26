/** Where the names of places go, so that they lie on nothing and on none of each other. */

import type { Place } from "./sound-map";

/** The side of its dot a name is on. */
export type Side = "right" | "left" | "above" | "below";
const SIDES: readonly Side[] = ["right", "left", "above", "below"];

/** From the middle of a place to the nearest edge of its name, and how high a name is, in pixels. */
const GAP_PX = 8;
const HIGH_PX = 17;
/** How far round a place nothing should lie: the dot of a part may be on it. */
const CLEAR_PX = 13;
/** Farther off than this is far enough. */
const FREE_PX = 24;

interface Box {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

/** A side for every name, on a map of this size with so much ground round it. */
export function sidesOf(
  marks: readonly { readonly name: string; readonly at: Place }[],
  { width, height }: { readonly width: number; readonly height: number },
  margin: number,
  font: string,
): Side[] {
  const ruler = document.createElement("canvas").getContext("2d");
  if (ruler) ruler.font = font;
  const wide = (name: string): number => ruler?.measureText(name).width ?? 7 * name.length;
  const middle = ({ at }: { at: Place }): { x: number; y: number } => ({ x: at[0] * width, y: (1 - at[1]) * height });
  const taken: Box[] = marks.map((mark) => {
    const { x, y } = middle(mark);
    return { left: x - CLEAR_PX, right: x + CLEAR_PX, top: y - CLEAR_PX, bottom: y + CLEAR_PX };
  });
  return marks.map((mark, i) => {
    const { x, y } = middle(mark);
    const long = wide(mark.name);
    const box = (side: Side): Box => {
      const middles: Readonly<Record<Side, readonly [number, number]>> = {
        right: [x + GAP_PX + long / 2, y],
        left: [x - GAP_PX - long / 2, y],
        above: [x, y - GAP_PX - HIGH_PX / 2],
        below: [x, y + GAP_PX + HIGH_PX / 2],
      };
      const [cx, cy] = middles[side];
      return { left: cx - long / 2, right: cx + long / 2, top: cy - HIGH_PX / 2, bottom: cy + HIGH_PX / 2 };
    };
    const ground = { left: 4 - margin, top: 4 - margin, right: width + margin - 4, bottom: height + margin - 4 };
    // On nothing at all, and then as far from the rest as may be, or it might be taken for
    // the name of a neighbour. In whole pixels, or the dust of adding up would decide.
    const cost = (b: Box): number => {
      const others = taken.filter((_, j) => j !== i);
      const over = others.reduce((sum, other) => sum + shared(b, other), long * HIGH_PX - shared(b, ground));
      const close = others.reduce((sum, other) => sum + Math.max(0, FREE_PX - between(b, other)), 0);
      return Math.round(100 * over + close);
    };
    const [best = "right"] = [...SIDES].sort((a, b) => cost(box(a)) - cost(box(b)));
    taken.push(box(best));
    return best;
  });
}

/** How much two boxes have in common, in square pixels. */
function shared(a: Box, b: Box): number {
  const [across, down] = [
    Math.min(a.right, b.right) - Math.max(a.left, b.left),
    Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top),
  ];
  return Math.max(0, across) * Math.max(0, down);
}

/** How far one box is from another, in pixels. */
function between(a: Box, b: Box): number {
  return Math.hypot(
    Math.max(0, a.left - b.right, b.left - a.right),
    Math.max(0, a.top - b.bottom, b.top - a.bottom),
  );
}
