import type { JSX } from 'solid-js';

type P = { size?: number; class?: string };

function svg(children: JSX.Element, { size = 16, class: cls }: P) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
      stroke-linejoin="round"
      class={cls}
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const IconCloud = (p: P) => svg(<path d="M7 18h10a4 4 0 0 0 .6-7.96A6 6 0 0 0 6.1 9.1 4.5 4.5 0 0 0 7 18z" />, p);
export const IconPlus = (p: P) => svg(<path d="M12 5v14M5 12h14" />, p);
export const IconHome = (p: P) => svg(<><path d="M3 11l9-7 9 7" /><path d="M5 10v10h14V10" /></>, p);
export const IconNote = (p: P) => svg(<><path d="M6 3h9l4 4v14H6z" /><path d="M14 3v5h5M9 13h7M9 17h5" /></>, p);
export const IconStar = (p: P) => svg(<path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z" />, p);
export const IconCheck = (p: P) => svg(<path d="M5 12l5 5 9-10" />, p);
export const IconTasks = (p: P) => svg(<><rect x="4" y="4" width="16" height="16" rx="3" /><path d="M8 12l3 3 5-6" /></>, p);
export const IconSearch = (p: P) => svg(<><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></>, p);
export const IconBook = (p: P) => svg(<><path d="M5 4h11a3 3 0 013 3v13H8a3 3 0 01-3-3z" /><path d="M5 17a3 3 0 013-3h11" /></>, p);
export const IconTag = (p: P) => svg(<><path d="M3 12V4h8l10 10-8 8z" /><circle cx="7.5" cy="8.5" r="1.3" /></>, p);
export const IconTrash = (p: P) => svg(<><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" /></>, p);
export const IconSettings = (p: P) =>
  svg(<><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 00.3 1.8l.1.1a2 2 0 11-2.8 2.8l-.1-.1a1.7 1.7 0 00-1.8-.3 1.7 1.7 0 00-1 1.5V21a2 2 0 11-4 0v-.1a1.7 1.7 0 00-1.1-1.5 1.7 1.7 0 00-1.8.3l-.1.1a2 2 0 11-2.8-2.8l.1-.1a1.7 1.7 0 00.3-1.8 1.7 1.7 0 00-1.5-1H3a2 2 0 110-4h.1a1.7 1.7 0 001.5-1.1 1.7 1.7 0 00-.3-1.8l-.1-.1a2 2 0 112.8-2.8l.1.1a1.7 1.7 0 001.8.3H9a1.7 1.7 0 001-1.5V3a2 2 0 114 0v.1a1.7 1.7 0 001 1.5 1.7 1.7 0 001.8-.3l.1-.1a2 2 0 112.8 2.8l-.1.1a1.7 1.7 0 00-.3 1.8V9a1.7 1.7 0 001.5 1H21a2 2 0 110 4h-.1a1.7 1.7 0 00-1.5 1z" /></>, p);
export const IconSun = (p: P) => svg(<><circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" /></>, p);
export const IconMoon = (p: P) => svg(<path d="M21 12.8A9 9 0 1111.2 3a7 7 0 009.8 9.8z" />, p);
export const IconEdit = (p: P) => svg(<><path d="M4 20h4L19 9l-4-4L4 16z" /><path d="M13.5 6.5l4 4" /></>, p);
export const IconX = (p: P) => svg(<path d="M6 6l12 12M18 6L6 18" />, p);
export const IconMore = (p: P) => svg(<><circle cx="5" cy="12" r="1.2" /><circle cx="12" cy="12" r="1.2" /><circle cx="19" cy="12" r="1.2" /></>, p);
export const IconLock = (p: P) => svg(<><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 018 0v4" /></>, p);
export const IconInfo = (p: P) => svg(<><circle cx="12" cy="12" r="9" /><path d="M12 11v5M12 8h.01" /></>, p);
export const IconMail = (p: P) => svg(<><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M3 7l9 6 9-6" /></>, p);
export const IconHistory = (p: P) => svg(<><path d="M3 12a9 9 0 103-6.7L3 8" /><path d="M3 3v5h5M12 7v5l3 2" /></>, p);
export const IconDownload = (p: P) => svg(<path d="M12 4v11M7 10l5 5 5-5M5 20h14" />, p);
export const IconShare = (p: P) => svg(<><circle cx="18" cy="5" r="2.5" /><circle cx="6" cy="12" r="2.5" /><circle cx="18" cy="19" r="2.5" /><path d="M8.2 10.8l7.6-4.4M8.2 13.2l7.6 4.4" /></>, p);
export const IconPaperclip = (p: P) => svg(<path d="M20 11l-8.5 8.5a5 5 0 01-7-7L13 4a3.5 3.5 0 015 5l-8.5 8.5a2 2 0 01-3-3L14 7" />, p);
export const IconBold = (p: P) => svg(<path d="M7 4h6a4 4 0 010 8H7zM7 12h7a4 4 0 010 8H7z" />, p);
export const IconItalic = (p: P) => svg(<path d="M10 4h8M6 20h8M14 4l-4 16" />, p);
export const IconUnderline = (p: P) => svg(<path d="M7 4v7a5 5 0 0010 0V4M5 20h14" />, p);
export const IconStrike = (p: P) => svg(<path d="M4 12h16M16 6.5A4 4 0 0012 5c-2.5 0-4 1.3-4 3 0 1.4 1 2.3 3 3M8 17.5A4 4 0 0012 19c2.5 0 4-1.3 4-3" />, p);
export const IconHighlight = (p: P) => svg(<><path d="M9 11l-5 5v4h4l5-5" /><path d="M14 4l6 6-7 7-6-6z" /></>, p);
export const IconCode = (p: P) => svg(<path d="M8 7l-5 5 5 5M16 7l5 5-5 5" />, p);
export const IconList = (p: P) => svg(<path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01" />, p);
export const IconListOrdered = (p: P) => svg(<path d="M10 6h10M10 12h10M10 18h10M4 4v4M3 18h3l-3 3h3M3 11h2.5l-2.5 3h3" />, p);
export const IconQuote = (p: P) => svg(<path d="M7 7h4v4c0 3-2 5-4 6M15 7h4v4c0 3-2 5-4 6" />, p);
export const IconTable = (p: P) => svg(<><rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 10h18M3 15h18M9 4v16M15 4v16" /></>, p);
export const IconLink = (p: P) => svg(<path d="M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1" />, p);
export const IconUndo = (p: P) => svg(<path d="M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3" />, p);
export const IconRedo = (p: P) => svg(<path d="M15 14l5-5-5-5M20 9H10a6 6 0 000 12h3" />, p);
export const IconHr = (p: P) => svg(<path d="M4 12h16" />, p);
export const IconImage = (p: P) => svg(<><rect x="3" y="4" width="18" height="16" rx="2" /><circle cx="9" cy="10" r="2" /><path d="M21 16l-5-5-9 9" /></>, p);
export const IconAlignLeft = (p: P) => svg(<path d="M4 6h16M4 10h10M4 14h16M4 18h10" />, p);
export const IconAlignCenter = (p: P) => svg(<path d="M4 6h16M7 10h10M4 14h16M7 18h10" />, p);
export const IconCopy = (p: P) => svg(<><rect x="8" y="8" width="12" height="12" rx="2" /><path d="M16 8V5a1 1 0 00-1-1H5a1 1 0 00-1 1v10a1 1 0 001 1h3" /></>, p);
export const IconPin = (p: P) => svg(<path d="M15 3l6 6-3 1-4 4 1 5-2 2-4-4-5 5M9 10l4-4 1-3" />, p);
export const IconRestore = (p: P) => svg(<path d="M3 12a9 9 0 109-9 9 9 0 00-6.4 2.6L3 8M3 3v5h5" />, p);
export const IconSidebar = (p: P) => svg(<><rect x="3" y="4" width="18" height="16" rx="2" /><path d="M9 4v16" /></>, p);
export const IconChevron = (p: P) => svg(<path d="M6 9l6 6 6-6" />, p);
export const IconSave = (p: P) => svg(<><path d="M5 3h11l3 3v15H5z" /><path d="M8 3v5h7M8 21v-7h8v7" /></>, p);
export const IconSparkle = (p: P) => svg(<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8z" />, p);
export const IconMessage = (p: P) => svg(<path d="M4 5h16v11H9l-5 4z" />, p);
