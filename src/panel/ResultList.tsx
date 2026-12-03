import {
  AppWindow,
  Bookmark,
  Calculator,
  Earth,
  FileCode,
  FileText,
  Folder,
  Globe,
  Languages,
  Link,
  Settings2,
  SquareTerminal,
  type LucideIcon,
} from "lucide-react";
import { Fragment, useEffect, useRef, useState } from "react";
import type { Platform, ResultKind, SearchResult } from "../bridge";
import { t, type MessageKey } from "../i18n";
import { EmptyState } from "./EmptyState";
import { quickRunLabel } from "./keys";
import { pointerMoved, type PointerPosition } from "./pointer";

const KIND_ICONS: Readonly<Record<ResultKind, LucideIcon>> = {
  command: SquareTerminal,
  app: AppWindow,
  file: FileText,
  folder: Folder,
  script: FileCode,
  quicklink: Link,
  setting: Settings2,
  translate: Languages,
  calculator: Calculator,
  url: Earth,
  bookmark: Bookmark,
  web: Globe,
};

const KIND_LABELS: Readonly<Record<ResultKind, MessageKey>> = {
  command: "panel.kind.command",
  app: "panel.kind.app",
  file: "panel.kind.file",
  folder: "panel.kind.folder",
  script: "panel.kind.script",
  quicklink: "panel.kind.quicklink",
  setting: "panel.kind.setting",
  translate: "panel.kind.translate",
  calculator: "panel.kind.calculator",
  url: "panel.kind.url",
  bookmark: "panel.kind.bookmark",
  web: "panel.kind.web",
};

/** The kind whose heading a kind's rows share: files and folders are one. */
function sectionGroup(kind: ResultKind): ResultKind {
  return kind === "folder" ? "file" : kind;
}

const KIND_SECTIONS: Readonly<Record<ResultKind, MessageKey>> = {
  command: "panel.section.command",
  app: "panel.section.app",
  file: "panel.section.file",
  folder: "panel.section.file",
  script: "panel.section.script",
  quicklink: "panel.section.quicklink",
  setting: "panel.section.setting",
  translate: "panel.section.translate",
  calculator: "panel.section.calculator",
  url: "panel.section.url",
  bookmark: "panel.section.bookmark",
  web: "panel.section.web",
};

/** The heading of a kind's rows; the settings app is named per platform. */
function sectionOf(kind: ResultKind, platform: Platform): MessageKey {
  return kind === "setting" && platform === "macos"
    ? "panel.section.settingMac"
    : KIND_SECTIONS[kind];
}

const ICON_SIZE = 28;
/** The kind's line icon sits inside the 28 px slot. */
const KIND_ICON_SIZE = 18;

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
    <Icon size={KIND_ICON_SIZE} aria-hidden className="panel-result-icon" />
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
  /** Changes when the panel opens: where the pointer was is forgotten. */
  readonly opening: number;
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
  opening,
}: ResultListProps) {
  const selectedRef = useRef<HTMLLIElement>(null);
  /** Where the pointer was last seen over the list (screen coordinates). */
  const pointer = useRef<PointerPosition | null>(null);
  useEffect(() => {
    pointer.current = null;
  }, [opening]);

  const listRef = useRef<HTMLUListElement>(null);
  useEffect(() => {
    // The first row's section heading sits above it: show that too.
    if (selected === 0 && listRef.current) listRef.current.scrollTop = 0;
    else selectedRef.current?.scrollIntoView({ block: "nearest" });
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
    return pending ? (
      <div className="panel-message" role="status">
        {t("panel.loading")}
      </div>
    ) : (
      <EmptyState role="status">{t("panel.empty")}</EmptyState>
    );

  const onlyWeb = !pending && results.every((result) => result.kind === "web");

  return (
    <>
      {onlyWeb && <EmptyState compact>{t("panel.noLocal")}</EmptyState>}
      <ul
        ref={listRef}
        id={id}
        className="panel-results"
        role="listbox"
        aria-label={t("panel.results")}
        aria-busy={pending}
        // Where the pointer came in (or rests when the list appears under it)
        // is not a move.
        onMouseEnter={(event) => {
          pointer.current = { x: event.screenX, y: event.screenY };
        }}
        onMouseLeave={() => {
          pointer.current = null;
        }}
      >
        {results.map((result, index) => {
          const isSelected = index === selected;
          // The selected row shows the key that runs it.
          const keyLabel = isSelected ? "↵" : quickRunLabel(index, platform);
          // A quiet heading wherever the kind's group changes; the web
          // search items follow every other row, so they always get one.
          const group = sectionGroup(result.kind);
          const previous = results[index - 1];
          const startsSection =
            previous === undefined || sectionGroup(previous.kind) !== group;
          // Keyed by the row, so rows move (not remount) when late ones arrive.
          return (
            <Fragment key={result.id}>
              {startsSection && (
                <li
                  className="panel-section"
                  role="presentation"
                  aria-hidden
                  data-kind={group}
                >
                  {t(sectionOf(group, platform))}
                </li>
              )}
              <li
                id={`${id}-${index}`}
                ref={isSelected ? selectedRef : undefined}
                role="option"
                aria-selected={isSelected}
                data-kind={result.kind}
                className={
                  isSelected ? "panel-result is-selected" : "panel-result"
                }
                // Mouse movement, not entering, so a list scrolling under a
                // resting pointer does not steal the keyboard selection; the
                // mousemove browsers send after such a scroll is at the same
                // place and is ignored too.
                onMouseMove={(event) => {
                  const position = { x: event.screenX, y: event.screenY };
                  const moved = pointerMoved(pointer.current, position);
                  pointer.current = position;
                  if (moved && !isSelected) onHover(index);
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
                    <span
                      className="panel-result-subtitle"
                      title={result.subtitle}
                    >
                      {result.subtitle}
                    </span>
                  )}
                </span>
                {/* The headings are hidden from assistive technology. */}
                <span className="visually-hidden">
                  {t(KIND_LABELS[result.kind])}
                </span>
                {keyLabel && (
                  <kbd className="panel-result-key" aria-hidden>
                    {keyLabel}
                  </kbd>
                )}
              </li>
            </Fragment>
          );
        })}
      </ul>
    </>
  );
}
