import type { Bootstrap, LeftOutReason } from "../bridge/types";
import { t, type MessageKey } from "../i18n";
import { displayName } from "../shared/displayName";

/** How each refused script file is named in the settings window. */
const LEFT_OUT_KEYS: Readonly<Record<LeftOutReason, MessageKey>> = {
  outsideFolder: "settings.scripts.leftOut.outsideFolder",
  unsafeFile: "settings.scripts.leftOut.unsafeFile",
  unsafeFolder: "settings.scripts.leftOut.unsafeFolder",
};

/** "3 files were left out: a.sh (…), b.sh (…)", with how many more past those named. */
export function leftOutMessage(
  leftOut: Bootstrap["scriptsLeftOut"],
  total: number,
): string {
  const files = leftOut
    .map(({ fileName, reason }) =>
      t(LEFT_OUT_KEYS[reason], { file: displayName(fileName) }),
    )
    .join(", ");
  const count = Math.max(total, leftOut.length);
  const more = count - leftOut.length;
  return more > 0
    ? t("settings.scripts.leftOutMore", { count, files, more })
    : t("settings.scripts.leftOut", { count, files });
}
