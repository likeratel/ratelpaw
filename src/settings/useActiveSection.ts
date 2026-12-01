import { useCallback, useEffect, useRef, useState } from "react";

/**
 * The top band of the window that decides which section is "current": the
 * first section reaching into it wins. Its top is inset by a pixel, so the
 * section that ends exactly at the top of the window (the one above a
 * section a link scrolled to) is not in it.
 */
const ACTIVE_BAND = "-1px 0px -65% 0px";
/** The chosen section moving less than this keeps it current. */
const MOVE_SLACK_PX = 2;

/** A section chosen by a link, kept until it moves on screen. */
interface Pinned {
  readonly id: string;
  /** Where the link's jump left the section's top; null until then. */
  readonly top: number | null;
}

function sectionTop(id: string): number | null {
  return document.getElementById(id)?.getBoundingClientRect().top ?? null;
}

/**
 * Which of the page's sections (by element id) is at the top of the window,
 * for the sidebar. Starts with the first; follows scrolling once `ready`
 * (the sections are on the page). `choose` marks a section current at once
 * when its link is followed, also one too short to reach the top (the last
 * ones), until that section moves: the user scrolls, or the window is
 * resized and the page reflows.
 */
export function useActiveSection(
  ids: readonly string[],
  ready: boolean,
): readonly [string, (id: string) => void] {
  const [active, setActive] = useState(ids[0] ?? "");
  const pinned = useRef<Pinned | null>(null);
  const key = ids.join(" ");

  useEffect(() => {
    if (!ready || typeof IntersectionObserver === "undefined") return undefined;
    const sectionIds = key.split(" ");
    const visible = new Set<string>();
    /** Follows the page unless a pinned section has stayed where it was. */
    const update = () => {
      const pin = pinned.current;
      if (pin !== null) {
        const top = sectionTop(pin.id);
        const stayed =
          top !== null &&
          (pin.top === null || Math.abs(top - pin.top) < MOVE_SLACK_PX);
        if (stayed) return;
        pinned.current = null;
      }
      const first = sectionIds.find((id) => visible.has(id));
      if (first !== undefined) setActive(first);
    };
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visible.add(entry.target.id);
          else visible.delete(entry.target.id);
        }
        update();
      },
      { rootMargin: ACTIVE_BAND },
    );
    for (const id of sectionIds) {
      const element = document.getElementById(id);
      if (element) observer.observe(element);
    }
    // A scroll or reflow that leaves the band's sections as they were sends
    // no observer report, but may still move the pinned section.
    window.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    return () => {
      observer.disconnect();
      window.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
    };
  }, [key, ready]);

  const choose = useCallback((id: string) => {
    setActive(id);
    pinned.current = { id, top: null };
    // After the link's jump, before the observer reports it.
    requestAnimationFrame(() => {
      if (pinned.current?.id === id)
        pinned.current = { id, top: sectionTop(id) };
    });
  }, []);

  return [active, choose];
}
