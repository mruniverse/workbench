import { useLayoutEffect, useRef, useState } from "react";
import { STATUS_LABEL, formatDate, formatDateTime, formatRelative, isoString } from "../domain/format";
import type { ProjectStatus } from "../port/types";
import { ActiveIcon, BlockedIcon, DoneIcon, PausedIcon } from "./Icons";

const STATUS_ICON = { active: ActiveIcon, paused: PausedIcon, done: DoneIcon } as const;

/** Status is always spelled out; the icon and color only reinforce it. */
export function StatusBadge({ status }: { status: ProjectStatus }) {
  const StatusIcon = STATUS_ICON[status];
  return (
    <span className={`badge badge-${status}`}>
      <StatusIcon />
      {STATUS_LABEL[status]}
    </span>
  );
}

export function BlockedBadge() {
  return (
    <span className="badge badge-blocked">
      <BlockedIcon />
      Blocked
    </span>
  );
}

/** Relative time, optionally preceded by the calendar date; the exact time is in the tooltip. */
export function Timestamp({ at, now, withDate = false }: { at: number; now: number; withDate?: boolean }) {
  const relative = formatRelative(at, now);
  const date = formatDate(at);
  return (
    <time dateTime={isoString(at)} title={formatDateTime(at)}>
      {withDate && relative !== date ? `${date} · ${relative}` : relative}
    </time>
  );
}

/**
 * Plain text clamped to a number of lines, with a Show more/less toggle that only
 * appears when the text overflows. Expanded text scrolls inside a bounded region.
 */
export function ClampText({
  id,
  text,
  lines,
  className = "",
  label,
}: {
  id: string;
  text: string;
  lines: 2 | 3 | 4 | 6;
  className?: string;
  /** Accessible name for the expanded scroll region. */
  label: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState(false);
  const [overflowing, setOverflowing] = useState(false);

  useLayoutEffect(() => {
    const element = ref.current;
    if (!element || expanded) return;
    const measure = () => {
      setOverflowing(element.scrollHeight > element.clientHeight + 1);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [text, expanded]);

  return (
    <div className="clamp-wrap">
      <div
        ref={ref}
        id={id}
        className={`prose-text ${expanded ? "is-expanded" : `clamp clamp-${lines}`} ${className}`}
        {...(expanded ? { tabIndex: 0, role: "region", "aria-label": label } : {})}
      >
        {text}
      </div>
      {(overflowing || expanded) && (
        <button
          type="button"
          className="link-button"
          aria-expanded={expanded}
          aria-label={`${expanded ? "Show less" : "Show more"}: ${label}`}
          aria-controls={id}
          onClick={() => setExpanded((value) => !value)}
        >
          {expanded ? "Show less" : "Show more"}
        </button>
      )}
    </div>
  );
}
