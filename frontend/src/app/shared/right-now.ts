/** When it is, in a bar's width: what a take is called until somebody gives it a name. */
export function rightNow(): string {
  return new Date().toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}
