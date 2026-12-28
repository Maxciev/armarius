// What is given to be typed or pasted in another program, with "Copy": Settings › Assistant and
// Settings › Sharing.

import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { sayFailed } from "../messages";

/** Copies a text, and says so on the button until another text is there. */
export function CopyButton({ text, className, describedBy }: { text: string; className: string; describedBy: string }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState<string | null>(null);
  return (
    <button
      type="button"
      className={className}
      aria-describedby={describedBy}
      onClick={() => {
        navigator.clipboard.writeText(text).then(
          () => setCopied(text),
          (e) => sayFailed(t("said.notCopied"), e),
        );
      }}
    >
      {copied === text ? t("connector.copied") : t("connector.copy")}
    </button>
  );
}

/** One thing to type: what it is, itself, and "Copy". */
export function Field({ label, value }: { label: string; value: string }) {
  const id = useId();
  return (
    <div>
      <dt id={id} className="muted">
        {label}
      </dt>
      <dd>
        <code dir="ltr" className="connector-path">
          {value}
        </code>
        <CopyButton text={value} className="link small" describedBy={id} />
      </dd>
    </div>
  );
}
