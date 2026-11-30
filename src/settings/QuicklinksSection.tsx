import { ArrowDown, ArrowUp, Pencil, Trash2 } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import {
  MAX_QUICKLINK_KEYWORD,
  MAX_QUICKLINK_NAME,
  MAX_QUICKLINK_URL,
  type Quicklink,
} from "../bridge";
import { t, type MessageKey } from "../i18n";
import {
  draftOf,
  draftQuicklink,
  EMPTY_DRAFT,
  type Draft,
} from "./quicklinkDraft";
import { PENDING_PREFIX } from "./useSettingsForm";

const PENDING_KEY = `${PENDING_PREFIX}quicklink`;

function newId(): string {
  return `link-${crypto.randomUUID()}`;
}

interface QuicklinksSectionProps {
  readonly links: readonly Quicklink[];
  readonly onChange: (links: Quicklink[]) => void;
  /**
   * Whether the form holds a link not yet added or updated (`false`):
   * Save waits for it instead of dropping it.
   */
  readonly onPendingChange: (key: string, valid: boolean) => void;
}

/**
 * Inputs limit UTF-16 units; the rules count characters, which take up to
 * two units each, so the field allows that and the check decides.
 */
const UNITS_PER_CHARACTER = 2;

type Direction = -1 | 1;

/** `links` with the one at `index` moved one place up (-1) or down (1). */
function moved(
  links: readonly Quicklink[],
  index: number,
  direction: Direction,
): Quicklink[] {
  const target = index + direction;
  const next = [...links];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

/**
 * The list (move up and down, edit, remove) and a form that adds a link
 * or, after Edit, changes that one. Saved with the rest of the form.
 */
export function QuicklinksSection({
  links,
  onChange,
  onPendingChange,
}: QuicklinksSectionProps) {
  const [draft, setDraft] = useState<Draft>(EMPTY_DRAFT);
  /** The link the form edits, or null when it adds one. */
  const [editing, setEditing] = useState<string | null>(null);
  const [problem, setProblem] = useState<MessageKey | null>(null);
  const problemId = useId();
  const formHeadingId = useId();
  const nameInput = useRef<HTMLInputElement>(null);
  /** Buttons by `<id>:<action>`, to keep the focus on a moved row. */
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const [focusAfterMove, setFocusAfterMove] = useState<string | null>(null);
  const edited = links.find((link) => link.id === editing) ?? null;
  const pending =
    editing !== null ||
    [draft.name, draft.url, draft.keyword].some((text) => text.trim() !== "");
  useEffect(() => {
    onPendingChange(PENDING_KEY, !pending);
  }, [onPendingChange, pending]);
  useEffect(() => () => onPendingChange(PENDING_KEY, true), [onPendingChange]);

  // A link removed elsewhere (another window saved) cannot stay in the form.
  useEffect(() => {
    if (editing !== null && edited === null) {
      setEditing(null);
      setDraft(EMPTY_DRAFT);
    }
  }, [editing, edited]);

  useEffect(() => {
    if (focusAfterMove === null) return;
    buttons.current.get(focusAfterMove)?.focus();
    setFocusAfterMove(null);
  }, [focusAfterMove, links]);

  const register = (key: string) => (element: HTMLButtonElement | null) => {
    if (element === null) buttons.current.delete(key);
    else buttons.current.set(key, element);
  };

  const edit = (change: Partial<Draft>) => {
    setDraft((current) => ({ ...current, ...change }));
    setProblem(null);
  };

  const reset = () => {
    setDraft(EMPTY_DRAFT);
    setEditing(null);
    setProblem(null);
  };

  const submit = () => {
    const outcome = draftQuicklink(draft, links, editing ?? newId());
    if ("problem" in outcome) {
      setProblem(outcome.problem);
      return;
    }
    onChange(
      editing === null
        ? [...links, outcome.link]
        : links.map((link) => (link.id === editing ? outcome.link : link)),
    );
    reset();
  };

  const startEditing = (link: Quicklink) => {
    setEditing(link.id);
    setDraft(draftOf(link));
    setProblem(null);
    nameInput.current?.focus();
  };

  const move = (index: number, direction: Direction) => {
    const link = links[index];
    const target = index + direction;
    onChange(moved(links, index, direction));
    // At either end of the list the same button is disabled: use the other.
    const action =
      target === 0
        ? "down"
        : target === links.length - 1
          ? "up"
          : direction === -1
            ? "up"
            : "down";
    setFocusAfterMove(`${link.id}:${action}`);
  };

  return (
    <section
      id="quicklinks"
      className="settings-section"
      aria-labelledby="quicklinks-heading"
    >
      <h2 id="quicklinks-heading">{t("settings.quicklinks")}</h2>
      <p className="section-hint">{t("settings.quicklinks.hint")}</p>
      {links.length === 0 ? (
        <p className="section-hint">{t("settings.quicklinks.empty")}</p>
      ) : (
        <ul
          className="quicklink-list"
          aria-label={t("settings.quicklinks.list")}
        >
          {links.map((link, index) => (
            <li
              key={link.id}
              className={
                link.id === editing
                  ? "quicklink-row is-editing"
                  : "quicklink-row"
              }
            >
              <div className="quicklink-text">
                <span className="quicklink-name">{link.name}</span>
                {link.keyword !== undefined && (
                  <kbd className="quicklink-keyword">{link.keyword}</kbd>
                )}
                <span className="quicklink-url" title={link.url}>
                  {link.url}
                </span>
              </div>
              <div className="quicklink-actions">
                <button
                  ref={register(`${link.id}:up`)}
                  type="button"
                  className="icon-button"
                  aria-label={t("settings.quicklinks.moveUp", {
                    name: link.name,
                  })}
                  title={t("settings.quicklinks.moveUp", { name: link.name })}
                  disabled={index === 0}
                  onClick={() => move(index, -1)}
                >
                  <ArrowUp size={14} aria-hidden />
                </button>
                <button
                  ref={register(`${link.id}:down`)}
                  type="button"
                  className="icon-button"
                  aria-label={t("settings.quicklinks.moveDown", {
                    name: link.name,
                  })}
                  title={t("settings.quicklinks.moveDown", { name: link.name })}
                  disabled={index === links.length - 1}
                  onClick={() => move(index, 1)}
                >
                  <ArrowDown size={14} aria-hidden />
                </button>
                <button
                  type="button"
                  className="icon-button"
                  aria-label={t("settings.quicklinks.edit", {
                    name: link.name,
                  })}
                  title={t("settings.quicklinks.edit", { name: link.name })}
                  aria-pressed={link.id === editing}
                  onClick={() => startEditing(link)}
                >
                  <Pencil size={14} aria-hidden />
                </button>
                <button
                  type="button"
                  className="icon-button"
                  aria-label={t("settings.quicklinks.remove", {
                    name: link.name,
                  })}
                  title={t("settings.quicklinks.remove", { name: link.name })}
                  onClick={() => {
                    if (link.id === editing) reset();
                    onChange(links.filter((other) => other.id !== link.id));
                  }}
                >
                  <Trash2 size={14} aria-hidden />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div
        className="quicklink-form"
        role="group"
        aria-labelledby={formHeadingId}
        onKeyDown={(event) => {
          if (!(event.target instanceof HTMLInputElement)) return;
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Escape" && editing !== null) {
            event.preventDefault();
            reset();
            return;
          }
          // Enter in these fields adds the link instead of saving the form.
          const enter = event.code === "Enter" || event.code === "NumpadEnter";
          if (!enter) return;
          event.preventDefault();
          submit();
        }}
      >
        <h3 id={formHeadingId}>
          {edited === null
            ? t("settings.quicklinks.newLink")
            : t("settings.quicklinks.editing", { name: edited.name })}
        </h3>
        <div className="quicklink-fields">
          <label>
            <span>{t("settings.quicklinks.name")}</span>
            <input
              ref={nameInput}
              type="text"
              value={draft.name}
              maxLength={MAX_QUICKLINK_NAME * UNITS_PER_CHARACTER}
              onChange={(event) => edit({ name: event.target.value })}
            />
          </label>
          <label className="quicklink-add-url">
            <span>{t("settings.quicklinks.url")}</span>
            <input
              type="text"
              value={draft.url}
              maxLength={MAX_QUICKLINK_URL * UNITS_PER_CHARACTER}
              placeholder="https://www.google.com/search?q={query}"
              spellCheck={false}
              aria-describedby={problem === null ? undefined : problemId}
              onChange={(event) => edit({ url: event.target.value })}
            />
          </label>
          <label>
            <span>{t("settings.quicklinks.keyword")}</span>
            <input
              type="text"
              value={draft.keyword}
              maxLength={MAX_QUICKLINK_KEYWORD * UNITS_PER_CHARACTER}
              spellCheck={false}
              onChange={(event) => edit({ keyword: event.target.value })}
            />
          </label>
        </div>
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={submit}>
            {t(
              editing === null
                ? "settings.quicklinks.add"
                : "settings.quicklinks.update",
            )}
          </button>
          {editing !== null && (
            <button type="button" className="secondary-button" onClick={reset}>
              {t("settings.quicklinks.cancelEdit")}
            </button>
          )}
        </div>
      </div>
      {problem !== null && (
        <p id={problemId} className="notice is-error" role="alert">
          {t(problem)}
        </p>
      )}
    </section>
  );
}
