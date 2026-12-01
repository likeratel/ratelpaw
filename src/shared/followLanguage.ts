import type { Bridge, Language } from "../bridge";

/**
 * Calls `apply` with `Settings.language` from `get_bootstrap`, then with
 * every `settings-changed`, so the page follows a change made in the
 * settings window at once. A bootstrap answer that arrives after a change
 * is ignored: it may be older. Returns a function that stops following.
 */
export function followLanguage(
  bridge: Pick<Bridge, "getBootstrap" | "onSettingsChanged">,
  apply: (language: Language) => void,
): () => void {
  let changed = false;
  let stopped = false;
  let unlisten: (() => void) | null = null;
  bridge
    .onSettingsChanged((settings) => {
      if (stopped) return;
      changed = true;
      apply(settings.language);
    })
    .then((stop) => {
      if (stopped) stop();
      else unlisten = stop;
    })
    .catch((error: unknown) => {
      console.error("Following the language failed", error);
    });
  bridge
    .getBootstrap()
    .then(({ settings }) => {
      if (!stopped && !changed) apply(settings.language);
    })
    .catch((error: unknown) => {
      console.error("Loading the language failed", error);
    });
  return () => {
    stopped = true;
    unlisten?.();
  };
}
