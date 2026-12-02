import { useCallback, useEffect, useRef, useState } from "react";
import {
  bridge,
  errorCode,
  errorMessage,
  type Bootstrap,
  type Platform,
  type Settings,
  type ShortcutAction,
} from "../bridge";
import { useBridgeEvent } from "../shared/useBridgeEvent";
import { PENDING_PREFIX } from "./fields";
import { rebaseDraft } from "./rebaseDraft";

export type SaveStatus =
  | { readonly kind: "idle" }
  /**
   * Nothing was sent: a field holds text that is not a valid value
   * (`invalid`), or a sub-form holds an entry not yet added (`pending`).
   */
  | {
      readonly kind: "invalid";
      readonly invalid: boolean;
      readonly pending: boolean;
      /** The `setFieldValid` keys that stopped it. */
      readonly fields: readonly string[];
    }
  | { readonly kind: "saving" }
  | { readonly kind: "saved" }
  | {
      readonly kind: "failed";
      readonly code: string;
      readonly message: string;
      /** The settings that were refused. */
      readonly attempted: Settings;
    };

export type LoadState =
  | { readonly status: "loading" }
  | { readonly status: "error"; readonly message: string }
  | {
      readonly status: "ready";
      readonly platform: Platform;
      readonly saved: Settings;
      readonly draft: Settings;
      /** Stored shortcuts the system refused to register (taken by another app). */
      readonly unavailable: readonly ShortcutAction[];
      /** The settings file could not be used; defaults until saved. */
      readonly settingsUnreadable: boolean;
      /** Running window management apps whose shortcuts may overlap. */
      readonly windowManagers: readonly string[];
      /** The script folder in use. */
      readonly scriptFolder: string;
      /** The folder used when the settings name none. */
      readonly defaultScriptFolder: string;
      /** It is inside Downloads, a synced or a shared folder. */
      readonly scriptFolderShared: boolean;
      /** Its entries refused without being read (the first 50). */
      readonly scriptsLeftOut: Bootstrap["scriptsLeftOut"];
      /** How many were refused in all. */
      readonly scriptsLeftOutTotal: number;
      /** Stored quicklinks left out at launch; zero once saved. */
      readonly droppedQuicklinks: number;
    };

const onSettingsChanged = (listener: (settings: Settings) => void) =>
  bridge.onSettingsChanged(listener);

export function sameSettings(a: Settings, b: Settings): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Loads settings once and follows saves made by other windows. */
function useLoadedSettings() {
  const [load, setLoadState] = useState<LoadState>({ status: "loading" });
  const latest = useRef(load);
  const setLoad = useCallback((next: LoadState) => {
    latest.current = next;
    setLoadState(next);
  }, []);

  useEffect(() => {
    let disposed = false;
    bridge
      .getBootstrap()
      .then(
        ({
          settings,
          platform,
          unavailableShortcuts,
          settingsUnreadable,
          windowManagers,
          scriptFolder,
          defaultScriptFolder,
          scriptFolderShared,
          scriptsLeftOut,
          scriptsLeftOutTotal,
          droppedQuicklinks,
        }) => {
          if (!disposed)
            setLoad({
              status: "ready",
              platform,
              saved: settings,
              draft: settings,
              unavailable: unavailableShortcuts,
              settingsUnreadable,
              windowManagers,
              scriptFolder,
              defaultScriptFolder,
              scriptFolderShared,
              scriptsLeftOut,
              scriptsLeftOutTotal,
              droppedQuicklinks,
            });
        },
      )
      .catch((error: unknown) => {
        console.error("Loading settings failed", error);
        if (!disposed)
          setLoad({ status: "error", message: errorMessage(error) });
      });
    return () => {
      disposed = true;
    };
  }, [setLoad]);

  // Another window saved (or the panel paused recording): fields the user
  // has not edited follow it, unsaved edits stay.
  useBridgeEvent(onSettingsChanged, (settings) => {
    const current = latest.current;
    if (current.status !== "ready") return;
    setLoad({
      ...current,
      saved: settings,
      draft: rebaseDraft(current.draft, current.saved, settings),
    });
  });

  return { load, latest, setLoad };
}

export function useSettingsForm() {
  const { load, latest, setLoad } = useLoadedSettings();
  const [status, setStatus] = useState<SaveStatus>({ kind: "idle" });
  /**
   * Fields whose text is not a valid value (a retention of "0"), and
   * sub-forms holding an entry not yet added (keys starting with
   * `PENDING_PREFIX`): the draft does not have them, so saving is refused
   * until they are fixed, added or cleared, rather than dropping them.
   */
  const invalidFields = useRef<ReadonlySet<string>>(new Set());

  const setFieldValid = useCallback((field: string, valid: boolean) => {
    const current = invalidFields.current;
    if (valid === !current.has(field)) return;
    const next = new Set(current);
    if (valid) next.delete(field);
    else next.add(field);
    invalidFields.current = next;
    setStatus({ kind: "idle" });
  }, []);

  const update = useCallback(
    (change: (draft: Settings) => Settings) => {
      const current = latest.current;
      if (current.status !== "ready") return;
      setLoad({ ...current, draft: change(current.draft) });
      setStatus({ kind: "idle" });
    },
    [latest, setLoad],
  );

  // What the system holds can change on any save, failed or not.
  const refreshUnavailable = useCallback(async () => {
    try {
      const {
        unavailableShortcuts,
        settingsUnreadable,
        scriptFolder,
        scriptFolderShared,
        scriptsLeftOut,
        scriptsLeftOutTotal,
        droppedQuicklinks,
      } = await bridge.getBootstrap();
      const now = latest.current;
      if (now.status === "ready")
        setLoad({
          ...now,
          unavailable: unavailableShortcuts,
          settingsUnreadable,
          scriptFolder,
          scriptFolderShared,
          scriptsLeftOut,
          scriptsLeftOutTotal,
          droppedQuicklinks,
        });
    } catch (error) {
      console.error("Reading the shortcut status failed", error);
    }
  }, [latest, setLoad]);

  /** Saving unchanged settings retries shortcuts that were taken. */
  const save = useCallback(async () => {
    const current = latest.current;
    if (current.status !== "ready") return;
    if (invalidFields.current.size > 0) {
      const fields = [...invalidFields.current];
      setStatus({
        kind: "invalid",
        invalid: fields.some((field) => !field.startsWith(PENDING_PREFIX)),
        pending: fields.some((field) => field.startsWith(PENDING_PREFIX)),
        fields,
      });
      return;
    }
    const attempted = current.draft;
    setStatus({ kind: "saving" });
    try {
      const saved = await bridge.saveSettings(attempted);
      const now = latest.current;
      if (now.status === "ready") setLoad({ ...now, saved, draft: saved });
      setStatus({ kind: "saved" });
    } catch (error) {
      console.error("Saving settings failed", error);
      setStatus({
        kind: "failed",
        code: errorCode(error),
        message: errorMessage(error),
        attempted,
      });
    }
    await refreshUnavailable();
  }, [latest, setLoad, refreshUnavailable]);

  const dirty =
    load.status === "ready" && !sameSettings(load.draft, load.saved);

  return { load, status, dirty, update, save, setFieldValid };
}
