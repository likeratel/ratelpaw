import { createContext, useContext, type ReactNode } from "react";
import type { SectionId } from "./sections";

/** The section the window shows; the others stay mounted but hidden. */
export const ShownSection = createContext<SectionId | null>(null);

interface SettingsSectionProps {
  readonly id: SectionId;
  readonly title: string;
  readonly children: ReactNode;
}

/**
 * One page of the window, titled. Hidden while another is shown, but kept
 * mounted, so text typed in it (and whether it is valid) stays.
 */
export function SettingsSection({ id, title, children }: SettingsSectionProps) {
  const shown = useContext(ShownSection) === id;
  const headingId = `${id}-heading`;
  return (
    <section
      id={id}
      className="settings-section"
      aria-labelledby={headingId}
      hidden={!shown}
    >
      {/* Focusable, to take the focus when Save shows this section. */}
      <h2 id={headingId} tabIndex={-1}>
        {title}
      </h2>
      {children}
    </section>
  );
}

interface SettingsBlockProps {
  /** A small heading above the group. */
  readonly title?: string;
  readonly titleId?: string;
  readonly children: ReactNode;
}

/** A group with its optional title, actions and messages, spaced alike. */
export function SettingsBlock({
  title,
  titleId,
  children,
}: SettingsBlockProps) {
  return (
    <div className="settings-block">
      {title !== undefined && (
        <h3 id={titleId} className="group-title">
          {title}
        </h3>
      )}
      {children}
    </div>
  );
}

interface SettingsRowProps {
  /** The label (or text) on the left. */
  readonly label: ReactNode;
  /** The control on the right. */
  readonly control?: ReactNode;
  /** Messages under the row, across its width. */
  readonly messages?: ReactNode;
  /** A value that may be long (a path): it takes the room left. */
  readonly wide?: boolean;
  readonly className?: string;
}

/** A row of a group: label on the left, control on the right. */
export function SettingsRow({
  label,
  control,
  messages,
  wide = false,
  className,
}: SettingsRowProps) {
  const classes = ["settings-row", wide ? "is-wide" : null, className ?? null]
    .filter((name): name is string => name !== null)
    .join(" ");
  return (
    <div className={classes}>
      <div className="row-label">{label}</div>
      {control !== undefined && <div className="row-control">{control}</div>}
      {messages}
    </div>
  );
}
