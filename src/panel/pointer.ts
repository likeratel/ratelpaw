// Whether a mousemove is the pointer moving. After `scrollIntoView` scrolls
// the list under a resting pointer, WebKit and Chromium dispatch a mousemove
// at the same place; it must not count as the user pointing at a row.

/** A pointer position in screen coordinates. */
export interface PointerPosition {
  readonly x: number;
  readonly y: number;
}

/**
 * Whether `next` differs from the last position seen. With none seen yet
 * (the pointer just came in, or the panel just opened) the event only
 * records where the pointer is: it is not a move.
 */
export function pointerMoved(
  last: PointerPosition | null,
  next: PointerPosition,
): boolean {
  return last !== null && (last.x !== next.x || last.y !== next.y);
}
