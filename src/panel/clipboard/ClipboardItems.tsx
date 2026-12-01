import { Image as ImageIcon, Type } from "lucide-react";
import { useEffect, useRef } from "react";
import type { ClipboardItem } from "../../bridge";
import { currentLocale, t } from "../../i18n";
import { formatCopiedAt, textTitle } from "./format";

const VISUAL_SIZE = 28;

export function itemTitle(item: ClipboardItem): string {
  if (item.kind === "image" && item.image)
    return t("clipboard.imageSize", {
      width: item.image.width,
      height: item.image.height,
    });
  return textTitle(item.text ?? "");
}

function sourceLabel(item: ClipboardItem): string {
  return item.sourceApp ?? t("clipboard.unknownApp");
}

interface ClipboardItemsProps {
  readonly id: string;
  readonly items: readonly ClipboardItem[];
  readonly selected: number;
  readonly now: number;
  readonly onHover: (index: number) => void;
  readonly onPick: (index: number) => void;
}

export function ClipboardItems({
  id,
  items,
  selected,
  now,
  onHover,
  onPick,
}: ClipboardItemsProps) {
  const selectedRef = useRef<HTMLLIElement>(null);

  useEffect(() => {
    selectedRef.current?.scrollIntoView({ block: "nearest" });
  }, [selected, items]);

  return (
    <ul
      id={id}
      className="clipboard-items"
      role="listbox"
      aria-label={t("clipboard.items")}
    >
      {items.map((item, index) => {
        const isSelected = index === selected;
        return (
          <li
            key={item.id}
            id={`${id}-${index}`}
            ref={isSelected ? selectedRef : undefined}
            role="option"
            aria-selected={isSelected}
            className={
              isSelected ? "clipboard-item is-selected" : "clipboard-item"
            }
            onMouseMove={() => {
              if (!isSelected) onHover(index);
            }}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => onPick(index)}
          >
            <span className="clipboard-item-visual" aria-hidden>
              {item.image ? (
                <img
                  src={item.image.url}
                  alt=""
                  width={VISUAL_SIZE}
                  height={VISUAL_SIZE}
                  loading="lazy"
                  decoding="async"
                  draggable={false}
                />
              ) : item.kind === "image" ? (
                <ImageIcon size={18} />
              ) : (
                <Type size={18} />
              )}
            </span>
            <span className="clipboard-item-text">
              <span className="clipboard-item-title">{itemTitle(item)}</span>
              <span className="clipboard-item-meta">
                {sourceLabel(item)} ·{" "}
                {formatCopiedAt(item.copiedAt, now, currentLocale())}
              </span>
            </span>
          </li>
        );
      })}
    </ul>
  );
}

interface ClipboardPreviewProps {
  readonly item: ClipboardItem;
  readonly now: number;
}

export function ClipboardPreview({ item, now }: ClipboardPreviewProps) {
  const truncated =
    item.text !== null &&
    item.textLength !== null &&
    Array.from(item.text).length < item.textLength;
  return (
    <section
      className="clipboard-preview"
      aria-label={t("clipboard.preview")}
      aria-live="polite"
    >
      <div className="clipboard-preview-content">
        {item.image ? (
          <img
            className="clipboard-preview-image"
            src={item.image.url}
            alt={itemTitle(item)}
            draggable={false}
          />
        ) : (
          <pre className="clipboard-preview-text">{item.text}</pre>
        )}
      </div>
      {truncated && (
        <p className="clipboard-preview-note">
          {t("clipboard.truncated", {
            shown: Array.from(item.text ?? "").length,
            count: item.textLength ?? 0,
          })}
        </p>
      )}
      <dl className="clipboard-preview-meta">
        <dt>{t("clipboard.meta.source")}</dt>
        <dd>{sourceLabel(item)}</dd>
        <dt>{t("clipboard.meta.copied")}</dt>
        <dd>{formatCopiedAt(item.copiedAt, now, currentLocale())}</dd>
        <dt>{t("clipboard.meta.content")}</dt>
        <dd>
          {item.kind === "image"
            ? itemTitle(item)
            : t("clipboard.characters", { count: item.textLength ?? 0 })}
        </dd>
      </dl>
    </section>
  );
}
