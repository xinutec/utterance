/** Why the microphone could not be opened, for the person who can do something about it. */
export function microphoneTrouble(err: unknown): string {
  if (err instanceof DOMException) {
    switch (err.name) {
      case "NotAllowedError":
        return "The microphone is not allowed here. Allow it in the browser's settings for this site and try again.";
      case "NotFoundError":
        return "No microphone was found.";
      case "NotReadableError":
        return "Another app is using the microphone.";
    }
  }
  return "The microphone could not be opened.";
}

/** What to say when there is nothing in a recording. */
export const NOTHING_HEARD = "Nothing was recorded. Is the right microphone chosen?";

/** What to say where a browser will not record at all. */
export const CANNOT_RECORD = "This browser cannot record here. It has to be opened over HTTPS.";
