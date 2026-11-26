import type { ProjectStatus } from "../port/types";

export const STATUS_LABEL: Record<ProjectStatus, string> = {
  active: "Active",
  paused: "Paused",
  done: "Done",
};

const LOCALE = "en-US";
const dateFormat = new Intl.DateTimeFormat(LOCALE, { month: "short", day: "numeric", year: "numeric" });
const dateTimeFormat = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" });
const relativeFormat = new Intl.RelativeTimeFormat(LOCALE, { numeric: "auto" });

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export function formatDate(ms: number): string {
  return dateFormat.format(ms);
}

export function formatDateTime(ms: number): string {
  return dateTimeFormat.format(ms);
}

export function isoString(ms: number): string {
  return new Date(ms).toISOString();
}

/** Relative wording for the last 30 days, then a calendar date. */
export function formatRelative(ms: number, now: number): string {
  const elapsed = now - ms;
  if (elapsed < MINUTE) return "just now";
  if (elapsed < HOUR) return relativeFormat.format(-Math.floor(elapsed / MINUTE), "minute");
  if (elapsed < DAY) return relativeFormat.format(-Math.floor(elapsed / HOUR), "hour");
  if (elapsed < 30 * DAY) return relativeFormat.format(-Math.floor(elapsed / DAY), "day");
  return formatDate(ms);
}
