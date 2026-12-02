import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { z } from "zod";
import {
  BridgeError,
  INVALID_RESPONSE_CODE,
  UNKNOWN_ERROR_CODE,
  type Bridge,
  type Listener,
  type Unlisten,
} from "./bridge";
import {
  accessibilityStatusSchema,
  argumentSchema,
  bookmarkAccessStatusSchema,
  bootstrapSchema,
  clipboardPageSchema,
  clipboardQuerySchema,
  clipIdSchema,
  inputSourceListSchema,
  panelModePayloadSchema,
  ipcErrorSchema,
  resultIdSchema,
  runOutcomeSchema,
  searchRequestSchema,
  searchResponseSchema,
  searchUpdatedSchema,
  settingsSchema,
  excludedAppChoiceSchema,
  scriptFolderChoiceSchema,
} from "./types";

/** Turns whatever a rejected `invoke` produced into a BridgeError. */
export function toBridgeError(raw: unknown): BridgeError {
  if (raw instanceof BridgeError) return raw;
  const parsed = ipcErrorSchema.safeParse(raw);
  if (parsed.success)
    return new BridgeError(parsed.data.code, parsed.data.message);
  if (raw instanceof Error)
    return new BridgeError(UNKNOWN_ERROR_CODE, raw.message);
  return new BridgeError(UNKNOWN_ERROR_CODE, String(raw));
}

/** Validates a payload from the core; a mismatch is a contract violation. */
export function parsePayload<T>(
  schema: z.ZodType<T>,
  raw: unknown,
  label: string,
): T {
  const parsed = schema.safeParse(raw);
  if (parsed.success) return parsed.data;
  throw new BridgeError(
    INVALID_RESPONSE_CODE,
    `Unexpected payload for ${label}: ${z.prettifyError(parsed.error)}`,
  );
}

async function call<T>(
  command: string,
  schema: z.ZodType<T>,
  args?: Record<string, unknown>,
): Promise<T> {
  let raw: unknown;
  try {
    raw = await invoke<unknown>(command, args);
  } catch (error) {
    throw toBridgeError(error);
  }
  return parsePayload(schema, raw, command);
}

// Window-scoped listeners: they receive broadcasts and events targeted at
// this window only (`panel-shown` goes to the panel).
async function subscribe<T>(
  event: string,
  schema: z.ZodType<T>,
  listener: Listener<T>,
): Promise<Unlisten> {
  return getCurrentWebviewWindow().listen<unknown>(event, ({ payload }) => {
    const parsed = schema.safeParse(payload);
    if (parsed.success) {
      listener(parsed.data);
      return;
    }
    console.error(
      `Ignored invalid "${event}" event`,
      z.prettifyError(parsed.error),
    );
  });
}

const nothing = z
  .null()
  .or(z.undefined())
  .transform(() => undefined);

export function createTauriBridge(): Bridge {
  return {
    getBootstrap: () => call("get_bootstrap", bootstrapSchema),
    search: (request) =>
      call("search", searchResponseSchema, {
        request: searchRequestSchema.parse(request),
      }),
    runResult: (id, argument = null) =>
      call("run_result", runOutcomeSchema, {
        id: resultIdSchema.parse(id),
        argument: argumentSchema.parse(argument),
      }),
    revealResult: (id) =>
      call("reveal_result", nothing, { id: resultIdSchema.parse(id) }),
    hidePanel: () => call("hide_panel", nothing),
    saveSettings: (settings) =>
      call("save_settings", settingsSchema, {
        settings: settingsSchema.parse(settings),
      }),
    openSettings: () => call("open_settings", nothing),
    quitApp: () => call("quit_app", nothing),
    listClipboard: (query) =>
      call("clipboard_list", clipboardPageSchema, {
        request: clipboardQuerySchema.parse({ query }),
      }),
    copyClip: (id) =>
      call("clipboard_copy", nothing, { id: clipIdSchema.parse(id) }),
    deleteClip: (id) =>
      call("clipboard_delete", nothing, { id: clipIdSchema.parse(id) }),
    clearClipboard: () => call("clipboard_clear", nothing),
    setClipboardRecording: (enabled) =>
      call("set_clipboard_recording", settingsSchema, {
        enabled: z.boolean().parse(enabled),
      }),
    chooseScriptFolder: () =>
      call("choose_script_folder", scriptFolderChoiceSchema),
    chooseExcludedApp: () =>
      call("choose_excluded_app", excludedAppChoiceSchema),
    openScriptFolder: () => call("open_script_folder", nothing),
    listInputSources: () => call("list_input_sources", inputSourceListSchema),
    accessibilityStatus: () =>
      call("accessibility_status", accessibilityStatusSchema),
    openAccessibilitySettings: () =>
      call("open_accessibility_settings", nothing),
    closePermissionWindow: () => call("close_permission_window", nothing),
    bookmarkAccessStatus: () =>
      call("bookmark_access_status", bookmarkAccessStatusSchema),
    openFullDiskAccessSettings: () =>
      call("open_full_disk_access_settings", nothing),
    restartApp: () => call("restart_app", nothing),
    onSettingsChanged: (listener) =>
      subscribe("settings-changed", settingsSchema, listener),
    onPanelShown: (listener) =>
      subscribe("panel-shown", panelModePayloadSchema, listener),
    onPanelModeRequested: (listener) =>
      subscribe("panel-mode-requested", panelModePayloadSchema, listener),
    onSearchUpdated: (listener) =>
      subscribe("search-updated", searchUpdatedSchema, listener),
    onWindowCommandFailed: (listener) =>
      subscribe("window-command-failed", ipcErrorSchema, listener),
  };
}
