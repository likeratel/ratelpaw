import { Fragment } from "react";

interface KeyHintProps {
  /** The keys, each drawn as a keycap. */
  readonly keys: readonly string[];
  readonly label: string;
}

/**
 * One entry of the footer's action bar: keycaps and what they do. The
 * spaces between keys and label stay in the text, so it reads as
 * "↵ esc Back" when copied or read aloud.
 */
export function KeyHint({ keys, label }: KeyHintProps) {
  return (
    <span className="key-hint">
      {keys.map((key) => (
        <Fragment key={key}>
          <kbd>{key}</kbd>{" "}
        </Fragment>
      ))}
      <span className="key-hint-label">{label}</span>
    </span>
  );
}
