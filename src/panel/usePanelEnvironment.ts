import { useCallback, useEffect, useState } from "react";
import { bridge, type Listener, type Settings } from "../bridge";
import { useBridgeEvent } from "../shared/useBridgeEvent";
import { panelEnvironment, type PanelEnvironment } from "./panelEnvironment";

const INITIAL: PanelEnvironment = {
  platform: "macos",
  clipboardShortcut: null,
};

const onSettingsChanged = (listener: Listener<Settings>) =>
  bridge.onSettingsChanged(listener);

/**
 * The platform and the working clipboard shortcut, from `get_bootstrap`;
 * read again after a save, which may change or free the shortcut.
 */
export function usePanelEnvironment(): PanelEnvironment {
  const [environment, setEnvironment] = useState<PanelEnvironment>(INITIAL);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let disposed = false;
    bridge
      .getBootstrap()
      .then((bootstrap) => {
        if (!disposed) setEnvironment(panelEnvironment(bootstrap));
      })
      .catch((error: unknown) => {
        console.error("Loading the platform failed", error);
      });
    return () => {
      disposed = true;
    };
  }, [revision]);
  const reload = useCallback(() => setRevision((count) => count + 1), []);
  useBridgeEvent(onSettingsChanged, reload);
  return environment;
}
