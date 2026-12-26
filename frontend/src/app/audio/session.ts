/**
 * Tell a phone what this page does with sound. An iPhone mutes a page with its ring
 * switch unless it is there to play something, and gives no microphone to one that is
 * only there to play. Other browsers have nothing to be told.
 */
export function useAudioFor(what: "playback" | "play-and-record"): void {
  const session: unknown = Reflect.get(navigator, "audioSession");
  if (typeof session === "object" && session !== null) Reflect.set(session, "type", what);
}
