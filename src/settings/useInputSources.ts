import { useEffect, useState } from "react";
import { bridge } from "../bridge";
import type { InputSourceList } from "./inputSourceOptions";

/** The input sources of this computer, listed once when the window opens. */
export function useInputSources(): InputSourceList {
  const [list, setList] = useState<InputSourceList>({ status: "loading" });
  useEffect(() => {
    let disposed = false;
    bridge
      .listInputSources()
      .then((sources) => {
        if (!disposed) setList({ status: "ready", sources });
      })
      .catch((error: unknown) => {
        console.error("Listing the input sources failed", error);
        if (!disposed) setList({ status: "error" });
      });
    return () => {
      disposed = true;
    };
  }, []);
  return list;
}
