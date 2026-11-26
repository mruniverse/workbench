import type { ReactNode } from "react";

/** Decorative 16px icons; meaning is always carried by adjacent text. */
function Icon({ children, size = 16 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}

export const GridIcon = () => (
  <Icon>
    <rect x="2" y="2" width="5" height="5" rx="1.2" />
    <rect x="9" y="2" width="5" height="5" rx="1.2" />
    <rect x="2" y="9" width="5" height="5" rx="1.2" />
    <rect x="9" y="9" width="5" height="5" rx="1.2" />
  </Icon>
);

export const ListIcon = () => (
  <Icon>
    <path d="M5.5 4h8M5.5 8h8M5.5 12h8" />
    <circle cx="2.5" cy="4" r=".6" fill="currentColor" />
    <circle cx="2.5" cy="8" r=".6" fill="currentColor" />
    <circle cx="2.5" cy="12" r=".6" fill="currentColor" />
  </Icon>
);

export const PlusIcon = () => (
  <Icon>
    <path d="M8 3v10M3 8h10" />
  </Icon>
);

export const ArrowLeftIcon = () => (
  <Icon>
    <path d="M13 8H3M7 4 3 8l4 4" />
  </Icon>
);

export const ActiveIcon = () => (
  <Icon size={12}>
    <circle cx="8" cy="8" r="5" fill="currentColor" stroke="none" />
  </Icon>
);

export const PausedIcon = () => (
  <Icon size={12}>
    <path d="M5.5 3.5v9M10.5 3.5v9" strokeWidth="2.4" />
  </Icon>
);

export const DoneIcon = () => (
  <Icon size={12}>
    <path d="m3 8.5 3.2 3L13 4.5" strokeWidth="2.2" />
  </Icon>
);

export const BlockedIcon = () => (
  <Icon size={12}>
    <path d="M8 1.8 14.6 13.5H1.4Z" fill="currentColor" stroke="none" />
    <path className="icon-cut" d="M8 6.2v3.4M8 11.6v.1" strokeWidth="1.6" />
  </Icon>
);

export const ArchiveIcon = () => (
  <Icon>
    <rect x="2" y="3" width="12" height="3" rx="1" />
    <path d="M3 6v6.5c0 .6.4 1 1 1h8c.6 0 1-.4 1-1V6M6.5 9h3" />
  </Icon>
);

export const RestoreIcon = () => (
  <Icon>
    <path d="M3 8a5 5 0 1 0 1.6-3.7M3 3v3h3" />
  </Icon>
);

export const PencilIcon = () => (
  <Icon>
    <path d="m10.5 2.5 3 3L6 13H3v-3Z" />
  </Icon>
);

export const FlagIcon = () => (
  <Icon>
    <path d="M3.5 14V2.5M3.5 3h8l-1.5 3 1.5 3h-8" />
  </Icon>
);

export const BookIcon = () => (
  <Icon size={28}>
    <path d="M2.5 3.5h4a2 2 0 0 1 1.5.7 2 2 0 0 1 1.5-.7h4v9h-4a1.5 1.5 0 0 0-1.5 1.5A1.5 1.5 0 0 0 6.5 12.5h-4Z" />
    <path d="M8 4.2V14" />
  </Icon>
);

export const CheckpointIcon = () => (
  <Icon size={12}>
    <circle cx="8" cy="8" r="4.5" fill="currentColor" stroke="none" />
  </Icon>
);

export const SwapIcon = () => (
  <Icon size={12}>
    <path d="M3 5.5h9.5M10 3l2.5 2.5L10 8M13 10.5H3.5M6 8l-2.5 2.5L6 13" strokeWidth="1.8" />
  </Icon>
);

export const LogoMark = () => (
  <svg className="logo-mark" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    <rect className="logo-bg" width="24" height="24" rx="6" />
    <path className="logo-lines" d="M6.5 8h11M6.5 12h7M6.5 16h4" fill="none" strokeWidth="2" strokeLinecap="round" />
  </svg>
);
