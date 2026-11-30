import type { TFunction } from "i18next";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";

/** Where problems and ideas are sent: read by the maintainer. */
export const CONTACT = "contact@armarius.app";

/** The system, as the window knows it ("Windows NT 10.0", "Mac OS X 14_5"): nothing more. */
export function systemName(agent = navigator.userAgent): string {
  return agent.match(/Windows NT [\d.]+|Mac OS X [\d_.]+|Android [\d.]+|Linux/)?.[0]?.replace(/_/g, ".") ?? "?";
}

/** The address of a new message to the maintainer, its subject and first lines written. */
export function reportAddress(subject: string, body: string): string {
  return `mailto:${CONTACT}?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body)}`;
}

/**
 * Opens a new message in the user's mail program, with the version of Armarius and the system
 * already written (and what went wrong, from an error page). Nothing is sent: the user writes,
 * reads and sends it, or not.
 */
export async function reportProblem(t: TFunction, detail?: string): Promise<void> {
  let version = "?";
  try {
    version = await getVersion();
  } catch {
    // (outside the application window, in the preview)
  }
  const subject = t("report.subject", { version });
  const body = t("report.body", { version, system: systemName(), detail: detail ? `\n${detail}\n` : "" });
  await openUrl(reportAddress(subject, body));
}
