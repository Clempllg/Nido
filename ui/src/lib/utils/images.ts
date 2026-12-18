/** Only these inline image formats are attached to messages (PNG and JPEG, base64). */
const IMAGE_DATA_URL = /^data:image\/(?:png|jpeg);base64,[A-Za-z0-9+/]+={0,2}$/;

/** Newest message images kept in memory per open chat; the backend still stores them all. */
export const MAX_IMAGES_IN_MEMORY = 24;

/** True for a PNG or JPEG base64 data URL and nothing else (no URLs, SVG, scripts, other schemes). */
export function isImageDataUrl(value: unknown): value is string {
  return typeof value === 'string' && IMAGE_DATA_URL.test(value);
}

/**
 * Prepares the messages of a loaded chat for display: images that are not PNG/JPEG data URLs are
 * dropped, and only the newest `MAX_IMAGES_IN_MEMORY` images are kept. Every image is a
 * multi-megabyte base64 string held in reactive state, so an old chat full of screenshots would
 * otherwise pin hundreds of megabytes; older messages simply show their text without the pictures.
 * Returns the same array when nothing needs to change.
 */
export function limitMessageImages<T extends { images?: string[] }>(
  messages: T[],
  max = MAX_IMAGES_IN_MEMORY
): T[] {
  let budget = max;
  let changed = false;
  const out = new Array<T>(messages.length);
  for (let i = messages.length - 1; i >= 0; i--) {
    const message = messages[i]!;
    const images = message.images;
    if (!images?.length) {
      out[i] = message;
      continue;
    }
    const valid = images.filter(isImageDataUrl);
    const kept = valid.slice(Math.max(0, valid.length - budget));
    budget -= kept.length;
    if (kept.length === images.length) {
      out[i] = message;
      continue;
    }
    changed = true;
    const next = { ...message };
    if (kept.length) next.images = kept;
    else delete next.images;
    out[i] = next;
  }
  return changed ? out : messages;
}
