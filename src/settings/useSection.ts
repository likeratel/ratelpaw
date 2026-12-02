import { useCallback, useEffect, useState } from "react";
import { sectionFromHash, type SectionId } from "./sections";

/**
 * The section shown, named by the URL hash (`#clipboard`), so the sidebar's
 * links are plain links and a section can be opened directly. `go` shows
 * another one the same way.
 */
export function useSection(): readonly [SectionId, (id: SectionId) => void] {
  const [section, setSection] = useState(() =>
    sectionFromHash(window.location.hash),
  );

  useEffect(() => {
    const follow = () => setSection(sectionFromHash(window.location.hash));
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  }, []);

  const go = useCallback((id: SectionId) => {
    window.location.hash = id;
  }, []);

  return [section, go];
}
