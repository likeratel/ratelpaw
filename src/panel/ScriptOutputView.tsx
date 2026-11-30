import { Copy } from "lucide-react";
import type { ScriptOutput } from "../bridge";
import { t } from "../i18n";

/** How the script ended, in words. */
export function outputStatus(output: ScriptOutput): string {
  if (output.timedOut)
    return t("output.timedOut", { seconds: output.timeoutSeconds });
  if (output.exitCode === null) return t("output.signal");
  return t("output.exitCode", { code: output.exitCode });
}

interface ScriptOutputViewProps {
  readonly output: ScriptOutput;
  readonly onCopy: () => void;
}

/** What an output-mode script printed, with its exit code. */
export function ScriptOutputView({ output, onCopy }: ScriptOutputViewProps) {
  const succeeded = !output.timedOut && output.exitCode === 0;
  return (
    <section
      className="panel-output"
      aria-label={t("output.label", { title: output.title })}
    >
      <header className="panel-output-header">
        <span className="panel-output-title">{output.title}</span>
        <span
          className={
            succeeded ? "panel-output-status" : "panel-output-status is-error"
          }
          role="status"
        >
          {outputStatus(output)}
        </span>
        <button
          type="button"
          className="panel-output-copy"
          // Keeps the focus in the search field.
          onMouseDown={(event) => event.preventDefault()}
          onClick={onCopy}
        >
          <Copy size={14} aria-hidden /> {t("output.copy")}
        </button>
      </header>
      {output.output === "" ? (
        <p className="panel-output-empty">{t("output.empty")}</p>
      ) : (
        <pre className="panel-output-text" tabIndex={-1}>
          {output.output}
        </pre>
      )}
      {output.truncated && (
        <p className="panel-output-note">{t("output.truncated")}</p>
      )}
    </section>
  );
}
