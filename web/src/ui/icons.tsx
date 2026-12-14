// Hand-drawn 20x20 stroke icons. Kept in one file so there is no icon-font or icon package.

import type { ReactNode } from 'react';

interface IconProps {
  className?: string;
  small?: boolean;
}

function make(paths: ReactNode, fill = false) {
  return function Icon({ className, small }: IconProps) {
    return (
      <svg
        className={`icon${small ? ' icon-sm' : ''}${className ? ` ${className}` : ''}`}
        viewBox="0 0 20 20"
        fill={fill ? 'currentColor' : 'none'}
        stroke={fill ? 'none' : 'currentColor'}
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        focusable="false"
      >
        {paths}
      </svg>
    );
  };
}

export const IconChat = make(<path d="M4 4.500h12a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H9l-4 3v-3H4a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1Z" />);
export const IconModels = make(
  <>
    <path d="m10 2.800 6.500 3.400L10 9.600 3.500 6.200 10 2.800Z" />
    <path d="m3.500 10 6.500 3.400 6.500-3.400M3.500 13.800l6.500 3.400 6.500-3.400" />
  </>,
);
export const IconMachine = make(
  <>
    <rect x="5" y="5" width="10" height="10" rx="1.500" />
    <rect x="8" y="8" width="4" height="4" rx="0.500" />
    <path d="M8 2.500V5M12 2.500V5M8 15v2.500M12 15v2.500M2.500 8H5M2.500 12H5M15 8h2.500M15 12h2.500" />
  </>,
);
export const IconTools = make(
  <path d="M12.200 3.200a3.600 3.600 0 0 0-4.300 4.700L3.300 12.500a1.600 1.600 0 0 0 0 2.300l1.900 1.900a1.600 1.600 0 0 0 2.300 0l4.600-4.600a3.600 3.600 0 0 0 4.700-4.300l-2.300 2.300-2.200-.6-.6-2.200 2.300-2.300a3.600 3.600 0 0 0-1.800-1.800Z" />,
);
export const IconSettings = make(
  <>
    <path d="M3 6h7M14 6h3M3 14h3M10 14h7" />
    <circle cx="12" cy="6" r="2" />
    <circle cx="8" cy="14" r="2" />
  </>,
);
export const IconLab = make(
  <path d="M8 2.500h4M8.500 2.500v5L4 15.200a1.500 1.500 0 0 0 1.300 2.300h9.400a1.500 1.500 0 0 0 1.300-2.300L11.500 7.500v-5M6.300 12.500h7.400" />,
);
export const IconPlus = make(<path d="M10 4v12M4 10h12" />);
export const IconSearch = make(
  <>
    <circle cx="9" cy="9" r="5" />
    <path d="m13 13 4 4" />
  </>,
);
export const IconSend = make(<path d="M10 16V4M5 9l5-5 5 5" />);
export const IconStop = make(<rect x="5.500" y="5.500" width="9" height="9" rx="1.500" />, true);
export const IconCopy = make(
  <>
    <rect x="7" y="7" width="9.500" height="9.500" rx="1.500" />
    <path d="M13 4.500A1.500 1.500 0 0 0 11.500 3.500h-6A1.500 1.500 0 0 0 4 5v6a1.500 1.500 0 0 0 1 1.400" />
  </>,
);
export const IconCheck = make(<path d="m4 10.500 4 4 8-9" />);
export const IconX = make(<path d="m5 5 10 10M15 5 5 15" />);
export const IconChevron = make(<path d="m6 8 4 4 4-4" />);
export const IconChevronRight = make(<path d="m8 6 4 4-4 4" />);
export const IconEdit = make(<path d="M4 16h3l9-9-3-3-9 9v3ZM11.500 5.500l3 3" />);
export const IconTrash = make(<path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.600L14 6M8.500 9v4.500M11.500 9v4.500" />);
export const IconRefresh = make(<path d="M16 10a6 6 0 1 1-1.800-4.300M16 3.500v3h-3" />);
export const IconImage = make(
  <>
    <rect x="3" y="4" width="14" height="12" rx="1.500" />
    <circle cx="7.500" cy="8.500" r="1.200" />
    <path d="m4 14.500 4-3.500 3 2.500 2.500-2 3.500 3" />
  </>,
);
/** An open book: how it works. */
export const IconGuide = make(
  <path d="M10 5.500C8.500 4.300 6.300 3.800 3.500 4v11c2.800-.2 5 .3 6.500 1.500 1.500-1.200 3.700-1.700 6.500-1.500V4c-2.800-.2-5 .3-6.500 1.500Zm0 0v11" />,
);
/** A framed picture with a spark: the Studio. */
export const IconStudio = make(
  <>
    <path d="M10.500 4H4.500A1.500 1.500 0 0 0 3 5.500v9A1.500 1.500 0 0 0 4.500 16h10a1.500 1.500 0 0 0 1.500-1.500V10" />
    <path d="m4 14 3.500-3.500 3 2.500 2-1.500" />
    <path d="M15 2.500 15.800 5 18 5.800 15.800 6.600 15 9l-.8-2.400L12 5.800l2.200-.8L15 2.500Z" />
  </>,
);
export const IconAlert = make(
  <>
    <path d="M10 3 2.500 16h15L10 3Z" />
    <path d="M10 8v4M10 14.200v.100" />
  </>,
);
export const IconInfo = make(
  <>
    <circle cx="10" cy="10" r="7" />
    <path d="M10 9v5M10 6.300v.100" />
  </>,
);
export const IconShield = make(<path d="M10 2.500 4 5v4.500c0 3.800 2.500 6.700 6 8 3.500-1.300 6-4.200 6-8V5l-6-2.500Z" />);
export const IconLock = make(
  <>
    <rect x="4.500" y="9" width="11" height="8" rx="1.500" />
    <path d="M7 9V6.500a3 3 0 0 1 6 0V9" />
  </>,
);
export const IconBrain = make(
  <>
    <path d="M10 4.500a2.500 2.500 0 0 0-4.800-.6A2.700 2.700 0 0 0 3.500 8.500 2.800 2.800 0 0 0 4 13a2.800 2.800 0 0 0 6 1.500V4.500Z" />
    <path d="M10 4.500a2.500 2.500 0 0 1 4.800-.6 2.700 2.700 0 0 1 1.700 4.600A2.800 2.800 0 0 1 16 13a2.800 2.800 0 0 1-6 1.500" />
  </>,
);
export const IconMenu = make(<path d="M3.500 6h13M3.500 10h13M3.500 14h13" />);
export const IconMore = make(
  <>
    <circle cx="5" cy="10" r="1.200" />
    <circle cx="10" cy="10" r="1.200" />
    <circle cx="15" cy="10" r="1.200" />
  </>,
  true,
);
export const IconFolder = make(<path d="M3 6a1.500 1.500 0 0 1 1.500-1.500h3L9.500 6.500h6A1.500 1.500 0 0 1 17 8v6.500a1.500 1.500 0 0 1-1.500 1.500h-11A1.500 1.500 0 0 1 3 14.500V6Z" />);
export const IconDownload = make(<path d="M10 3.500v9M6 9l4 4 4-4M4 16.500h12" />);
export const IconGauge = make(
  <>
    <path d="M3.500 14a6.500 6.500 0 1 1 13 0" />
    <path d="m10 14 3-4.500" />
  </>,
);
export const IconEye = make(
  <>
    <path d="M2.500 10S5.500 5 10 5s7.500 5 7.500 5-3 5-7.500 5-7.500-5-7.500-5Z" />
    <circle cx="10" cy="10" r="2" />
  </>,
);
export const IconHelp = make(
  <>
    <circle cx="10" cy="10" r="7" />
    <path d="M8 8a2 2 0 1 1 3 1.700c-.6.400-1 .800-1 1.500M10 13.800v.100" />
  </>,
);
export const IconStar = make(<path d="m10 3 2.100 4.400 4.900.6-3.600 3.300.9 4.800L10 13.800l-4.300 2.300.9-4.800L3 8l4.900-.6L10 3Z" />);
export const IconPlug = make(<path d="M7.500 3v4M12.500 3v4M5.500 7h9v2.500a4.500 4.500 0 0 1-9 0V7ZM10 14v3.500" />);
export const IconSun = make(
  <>
    <circle cx="10" cy="10" r="3.200" />
    <path d="M10 2.500v2M10 15.500v2M2.500 10h2M15.500 10h2M4.700 4.700l1.400 1.400M13.900 13.900l1.400 1.400M4.700 15.300l1.400-1.400M13.900 6.100l1.400-1.400" />
  </>,
);
export const IconMoon = make(<path d="M16 11.500A6.500 6.500 0 0 1 8.500 4a6.500 6.500 0 1 0 7.500 7.500Z" />);

/**
 * The mark: an abstract lotus, five petals over two lines of water. The centre petal is saffron;
 * the others take the theme's petal colour (moonlit white in the dark theme, white with an ink
 * edge in the light one).
 */
export function LotusMark({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <g fill="var(--petal)" stroke="var(--petal-edge)" strokeWidth="0.9" strokeLinejoin="round">
        <path d="M16 22.5C9.9 23.3 5.3 21 3 16.3c5.200-.5 10 1.700 13 6.200Z" opacity="0.78" />
        <path d="M16 22.5c6.100.8 10.700-1.500 13-6.200-5.200-.5-10 1.700-13 6.200Z" opacity="0.78" />
        <path d="M16 22.3C11 20.6 7.700 16.400 7.700 11c4.200 1.300 7.200 5.400 8.300 11.300Z" />
        <path d="M16 22.3c5-1.700 8.300-5.900 8.300-11.300-4.200 1.300-7.200 5.400-8.300 11.300Z" />
      </g>
      <path d="M16 5c3.700 4.900 3.700 11.300 0 17.300C12.300 16.300 12.300 9.900 16 5Z" fill="var(--accent)" />
      <path d="M9 26.5h14M12.500 29h7" stroke="var(--accent)" strokeWidth="1.3" strokeLinecap="round" fill="none" opacity="0.85" />
    </svg>
  );
}

/** Four thin parallel lines, after the strings of a veena. A quiet divider. */
export function Strings({ className }: { className?: string }) {
  return <span className={`strings${className ? ` ${className}` : ''}`} aria-hidden="true" />;
}
