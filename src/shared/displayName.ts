/**
 * Characters that could change how a file name reads: control characters
 * (Unicode Cc, such as a line break), format characters (Cf, Unicode 17:
 * bidi marks and overrides with which `txt.sh` can be made to look like
 * `hs.txt`, zero-width characters, tag characters, the soft hyphen, …) and
 * the line and paragraph separators (Zl U+2028, Zp U+2029). Listed
 * explicitly, not with `\p{Cf}`, so the set does not move with the engine's
 * Unicode version; the core's `log_name` (`FORMAT_CHARACTERS` in
 * `src-tauri/src/scripts/mod.rs`) spells out the same set.
 */
const DECEPTIVE =
  /[\u0000-\u001f\u007f-\u009f\u00ad\u0600-\u0605\u061c\u06dd\u070f\u0890-\u0891\u08e2\u180e\u200b-\u200f\u2028\u2029\u202a-\u202e\u2060-\u2064\u2066-\u206f\ufeff\ufff9-\ufffb\u{110bd}\u{110cd}\u{13430}-\u{1343f}\u{1bca0}-\u{1bca3}\u{1d173}-\u{1d17a}\u{e0001}\u{e0020}-\u{e007f}]/gu;

/** `name` with every deceptive character spelled out as `\u{…}`. */
export function displayName(name: string): string {
  return name.replace(DECEPTIVE, (character) => {
    const code = character.codePointAt(0) ?? 0;
    return `\\u{${code.toString(16).padStart(4, "0")}}`;
  });
}
