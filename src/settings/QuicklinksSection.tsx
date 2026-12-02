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
import { FIELD_KEYS } from "./fields";
import { SettingsBlock, SettingsRow, SettingsSection } from "./layout";

const PENDING_KEY = FIELD_KEYS.quicklinkPending;
const ICON_SIZE = 14;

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
  const nameId = useId();
  const urlId = useId();
  const keywordId = useId();
  const urlNoteId = `${urlId}-note`;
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
    <SettingsSection id="quicklinks" title={t("settings.quicklinks")}>
      <SettingsBlock>
        <div className="settings-group">
          {links.length === 0 ? (
            <SettingsRow
              label={
                <span className="row-muted">
                  {t("settings.quicklinks.empty")}
                </span>
              }
            />
          ) : (
            <ul
              className="group-list"
              aria-label={t("settings.quicklinks.list")}
            >
              {links.map((link, index) => (
                <li
                  key={link.id}
                  className={
                    link.id === editing
                      ? "settings-row quicklink-row is-editing"
                      : "settings-row quicklink-row"
                  }
                >
                  <div className="row-label quicklink-text">
                    <span className="quicklink-name">{link.name}</span>
                    {link.keyword !== undefined && (
                      <kbd className="quicklink-keyword">{link.keyword}</kbd>
                    )}
                    <span className="quicklink-url" title={link.url}>
                      {link.url}
                    </span>
                  </div>
                  <div className="row-control">
                    <button
                      ref={register(`${link.id}:up`)}
                      type="button"
                      className="icon-button"
                      aria-label={t("settings.quicklinks.moveUp", {
                        name: link.name,
                      })}
                      title={t("settings.quicklinks.moveUp", {
                        name: link.name,
                      })}
                      disabled={index === 0}
                      onClick={() => move(index, -1)}
                    >
                      <ArrowUp size={ICON_SIZE} aria-hidden />
                    </button>
                    <button
                      ref={register(`${link.id}:down`)}
                      type="button"
                      className="icon-button"
                      aria-label={t("settings.quicklinks.moveDown", {
                        name: link.name,
                      })}
                      title={t("settings.quicklinks.moveDown", {
                        name: link.name,
                      })}
                      disabled={index === links.length - 1}
                      onClick={() => move(index, 1)}
                    >
                      <ArrowDown size={ICON_SIZE} aria-hidden />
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
                      <Pencil size={ICON_SIZE} aria-hidden />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={t("settings.quicklinks.remove", {
                        name: link.name,
                      })}
                      title={t("settings.quicklinks.remove", {
                        name: link.name,
                      })}
                      onClick={() => {
                        if (link.id === editing) reset();
                        onChange(links.filter((other) => other.id !== link.id));
                      }}
                    >
                      <Trash2 size={ICON_SIZE} aria-hidden />
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </SettingsBlock>
      <SettingsBlock
        titleId={formHeadingId}
        title={
          edited === null
            ? t("settings.quicklinks.newLink")
            : t("settings.quicklinks.editing", { name: edited.name })
        }
      >
        <div
          className="settings-group"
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
            const enter =
              event.code === "Enter" || event.code === "NumpadEnter";
            if (!enter) return;
            event.preventDefault();
            submit();
          }}
        >
          <SettingsRow
            label={
              <label htmlFor={nameId}>{t("settings.quicklinks.name")}</label>
            }
            control={
              <input
                ref={nameInput}
                id={nameId}
                type="text"
                value={draft.name}
                maxLength={MAX_QUICKLINK_NAME * UNITS_PER_CHARACTER}
                onChange={(event) => edit({ name: event.target.value })}
              />
            }
          />
          <SettingsRow
            label={
              <label htmlFor={urlId}>{t("settings.quicklinks.url")}</label>
            }
            control={
              <input
                id={urlId}
                type="text"
                value={draft.url}
                maxLength={MAX_QUICKLINK_URL * UNITS_PER_CHARACTER}
                placeholder="https://www.google.com/search?q={query}"
                spellCheck={false}
                aria-describedby={
                  problem === null ? urlNoteId : `${urlNoteId} ${problemId}`
                }
                onChange={(event) => edit({ url: event.target.value })}
              />
            }
            messages={
              <p id={urlNoteId} className="row-note">
                {t("settings.quicklinks.hint")}
              </p>
            }
          />
          <SettingsRow
            label={
              <label htmlFor={keywordId}>
                {t("settings.quicklinks.keyword")}
              </label>
            }
            control={
              <input
                id={keywordId}
                type="text"
                value={draft.keyword}
                maxLength={MAX_QUICKLINK_KEYWORD * UNITS_PER_CHARACTER}
                spellCheck={false}
                onChange={(event) => edit({ keyword: event.target.value })}
              />
            }
          />
        </div>
        <div className="group-actions">
          {editing !== null && (
            <button type="button" className="secondary-button" onClick={reset}>
              {t("settings.quicklinks.cancelEdit")}
            </button>
          )}
          <button type="button" className="secondary-button" onClick={submit}>
            {t(
              editing === null
                ? "settings.quicklinks.add"
                : "settings.quicklinks.update",
            )}
          </button>
        </div>
        {problem !== null && (
          <p id={problemId} className="notice is-error" role="alert">
            {t(problem)}
          </p>
        )}
      </SettingsBlock>
    </SettingsSection>
  );
}
