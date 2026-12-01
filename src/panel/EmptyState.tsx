import type { ReactNode } from "react";
import stampUrl from "../assets/symbol.png";

/** Shown at 72 px; the image is drawn at twice that for Retina screens. */
const STAMP_SIZE = 72;
/** symbol.png is 1024 × 746. */
const STAMP_HEIGHT = Math.round((STAMP_SIZE * 746) / 1024);

interface EmptyStateProps {
  /** One plain sentence saying what to do next. */
  readonly children: ReactNode;
  /** A smaller version above other content (web search items). */
  readonly compact?: boolean;
  /** `status` for an answer the user waits for; omit for a side note. */
  readonly role?: "status";
}

/** The honey paw stamp with a sentence: nothing (local) to show. */
export function EmptyState({ children, compact, role }: EmptyStateProps) {
  return (
    <div className={compact ? "panel-empty is-compact" : "panel-empty"}>
      <img
        className="panel-empty-stamp"
        src={stampUrl}
        alt=""
        width={STAMP_SIZE}
        height={STAMP_HEIGHT}
        draggable={false}
      />
      <p className="panel-empty-text" role={role}>
        {children}
      </p>
    </div>
  );
}
