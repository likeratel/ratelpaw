import {
  AppWindow,
  FileCode,
  FileText,
  Link,
  SquareTerminal,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Platform, ResultKind, SearchResult } from "../bridge";
import { t, type MessageKey } from "../i18n";
import { quickRunLabel } from "./keys";

const KIND_ICONS: Readonly<Record<ResultKind, LucideIcon>> = {
  command: SquareTerminal,
  app: AppWindow,
  file: FileText,
  script: FileCode,
  quicklink: Link,
};

const KIND_LABELS: Readonly<Record<ResultKind, MessageKey>> = {
  command: "panel.kind.command",
  app: "panel.kind.app",
  file: "panel.kind.file",
  script: "panel.kind.script",
  quicklink: "panel.kind.quicklink",
};

const ICON_SIZE = 22;

/** The result's own icon, or its kind's while that loads or if it fails. */
function ResultIcon({ result }: { readonly result: SearchResult }) {
  const [failed, setFailed] = useState(false);
  if (result.icon && !failed)
    return (
      <img
        className="panel-result-image"
        src={result.icon}
        alt=""
        width={ICON_SIZE}
        height={ICON_SIZE}
        loading="lazy"
        decoding="async"
        draggable={false}
        onError={() => setFailed(true)}
      />
    );
  const Icon = KIND_ICONS[result.kind];
  return (
    <Icon size={ICON_SIZE - 4} aria-hidden className="panel-result-icon" />
  );
}

interface ResultListProps {
  readonly id: string;
  readonly results: readonly SearchResult[];
  readonly selected: number;
  readonly platform: Platform;
  readonly pending: boolean;
  readonly searchError: string | null;
  readonly onHover: (index: number) => void;
  readonly onRun: (index: number) => void;
}

export function ResultList({
  id,
  results,
  selected,
  platform,
  pending,
  searchError,
  onHover,
  onRun,
}: ResultListProps) {
  const selectedRef = useRef<HTMLLIElement>(null);

  useEffect(() => {
    selectedRef.current?.scrollIntoView({ block: "nearest" });
  }, [selected, results]);

  if (searchError)
    return (
      <div className="panel-message is-error" role="alert">
        {t("common.errorWithDetail", {
          summary: t("panel.searchFailed"),
          detail: searchError,
        })}
      </div>
    );
  if (results.length === 0)
    return (
      <div className="panel-message" role="status">
        {pending ? t("panel.loading") : t("panel.empty")}
      </div>
    );

  return (
    <ul
      id={id}
      className="panel-results"
      role="listbox"
      aria-label={t("panel.results")}
      aria-busy={pending}
    >
      {results.map((result, index) => {
        const isSelected = index === selected;
        const quickRun = quickRunLabel(index, platform);
        return (
          <li
            key={result.id}
            id={`${id}-${index}`}
            ref={isSelected ? selectedRef : undefined}
            role="option"
            aria-selected={isSelected}
            className={isSelected ? "panel-result is-selected" : "panel-result"}
            // Mouse movement, not entering, so a list scrolling under a
            // resting pointer does not steal the keyboard selection.
            onMouseMove={() => {
              if (!isSelected) onHover(index);
            }}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => onRun(index)}
          >
            <span className="panel-result-visual" aria-hidden>
              <ResultIcon result={result} />
            </span>
            <span className="panel-result-text">
              <span className="panel-result-title">
                {result.title}
                {result.argument?.value != null && (
                  <span className="panel-result-argument">
                    {result.argument.value}
                  </span>
                )}
              </span>
              {result.subtitle && (
                <span className="panel-result-subtitle" title={result.subtitle}>
                  {result.subtitle}
                </span>
              )}
            </span>
            <span className="panel-result-kind">
              {t(KIND_LABELS[result.kind])}
            </span>
            {quickRun && (
              <kbd className="panel-result-key" aria-hidden>
                {quickRun}
              </kbd>
            )}
          </li>
        );
      })}
    </ul>
  );
}
