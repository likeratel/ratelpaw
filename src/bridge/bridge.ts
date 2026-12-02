import type {
  Bootstrap,
  ClipboardPage,
  InputSource,
  IpcError,
  PanelModePayload,
  ScriptOutput,
  SearchRequest,
  SearchResponse,
  SearchUpdated,
  Settings,
} from "./types";

export type Unlisten = () => void;
export type Listener<T> = (payload: T) => void;

/** Everything the web UI may ask of the core. See CONTRACT.md. */
export interface Bridge {
  getBootstrap(): Promise<Bootstrap>;
  search(request: SearchRequest): Promise<SearchResponse>;
  /**
   * Runs a result, with the argument typed for it (scripts, quicklinks).
   * An output-mode script answers with its output; everything else with null.
   */
  runResult(id: string, argument?: string | null): Promise<ScriptOutput | null>;
  revealResult(id: string): Promise<void>;
  hidePanel(): Promise<void>;
  saveSettings(settings: Settings): Promise<Settings>;
  openSettings(): Promise<void>;
  quitApp(): Promise<void>;
  /** Clipboard items whose text or source app contains `query`, newest first. */
  listClipboard(query: string): Promise<ClipboardPage>;
  /**
   * Puts the item on the clipboard and closes the panel; nothing is pasted,
   * so the user pastes it wherever they want.
   */
  copyClip(id: string): Promise<void>;
  deleteClip(id: string): Promise<void>;
  clearClipboard(): Promise<void>;
  setClipboardRecording(enabled: boolean): Promise<Settings>;
  /**
   * Settings window: lets the user pick the script folder with the system
   * dialog. The folder (not saved yet), or null if they cancelled.
   */
  chooseScriptFolder(): Promise<string | null>;
  /**
   * Settings window: lets the user pick an app; what `excludedApps` should
   * hold for it (macOS bundle id, Windows executable name), or null.
   */
  chooseExcludedApp(): Promise<string | null>;
  /** Settings window: shows the script folder in use in Finder/Explorer. */
  openScriptFolder(): Promise<void>;
  /**
   * Settings window: the input sources the panel can switch to
   * (`Settings.inputSource`); empty where switching is not supported.
   */
  listInputSources(): Promise<InputSource[]>;
  /** Accessibility notice: whether ratelpaw has the permission now (macOS). */
  accessibilityStatus(): Promise<boolean>;
  /**
   * Accessibility notice, at the user's request: opens System Settings at
   * Privacy & Security › Accessibility (macOS).
   */
  openAccessibilitySettings(): Promise<void>;
  /** A permission notice: closes its own window. */
  closePermissionWindow(): Promise<void>;
  /**
   * Bookmark access notice: reads the bookmark files again and answers
   * whether macOS allows it now (Full Disk Access).
   */
  bookmarkAccessStatus(): Promise<boolean>;
  /**
   * Bookmark access notice, at the user's request: opens System Settings at
   * Privacy & Security › Full Disk Access (macOS).
   */
  openFullDiskAccessSettings(): Promise<void>;
  /** Bookmark access notice, at the user's request: restarts RatelPaw. */
  restartApp(): Promise<void>;
  onSettingsChanged(listener: Listener<Settings>): Promise<Unlisten>;
  onPanelShown(listener: Listener<PanelModePayload>): Promise<Unlisten>;
  onPanelModeRequested(listener: Listener<PanelModePayload>): Promise<Unlisten>;
  onSearchUpdated(listener: Listener<SearchUpdated>): Promise<Unlisten>;
  /** A window command started by a global shortcut failed. */
  onWindowCommandFailed(listener: Listener<IpcError>): Promise<Unlisten>;
}

/** Rejected value of every bridge call, mirroring the contract's IpcError. */
export class BridgeError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "BridgeError";
    this.code = code;
  }
}

export const UNKNOWN_ERROR_CODE = "unknown";
export const INVALID_RESPONSE_CODE = "invalid_response";

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

export function errorCode(error: unknown): string {
  return error instanceof BridgeError ? error.code : UNKNOWN_ERROR_CODE;
}
