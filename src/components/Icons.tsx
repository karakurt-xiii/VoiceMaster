import React from 'react';

interface IconProps {
  size?: number;
  className?: string;
}

export const LogoMark: React.FC<IconProps> = ({ size = 16, className }) => (
  <svg width={size} height={size} viewBox="0 0 20 20" fill="none" className={className} aria-hidden="true">
    <rect x="1.5" y="1.5" width="17" height="17" stroke="currentColor" strokeWidth="1.4" />
    <circle cx="10" cy="10" r="5" stroke="currentColor" strokeWidth="1.2" />
    <circle cx="10" cy="10" r="2" fill="#C86D44" />
  </svg>
);

export const MicIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <rect x="6.5" y="2" width="5" height="8" stroke="currentColor" strokeWidth="1.4" />
    <path d="M4 8.5V10C4 12.76 6.24 14 9 14C11.76 14 14 12.76 14 10V8.5" stroke="currentColor" strokeWidth="1.4" />
    <path d="M9 14V16.5M6.5 16.5H11.5" stroke="currentColor" strokeWidth="1.4" />
  </svg>
);

export const CableIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <rect x="2" y="6" width="4" height="6" stroke="currentColor" strokeWidth="1.4" />
    <rect x="12" y="6" width="4" height="6" stroke="currentColor" strokeWidth="1.4" />
    <path d="M6 9H12" stroke="#C86D44" strokeWidth="1.6" />
    <path d="M3.5 4V6M14.5 12V14" stroke="currentColor" strokeWidth="1.4" />
  </svg>
);

export const WaveIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <path d="M2 9H4.5L6.5 3.5L9 14.5L11.5 5.5L13.5 9H16" stroke="currentColor" strokeWidth="1.4" strokeLinecap="square" />
  </svg>
);

export const HeadphonesIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <path d="M3 10V8.5C3 5.19 5.69 2.5 9 2.5C12.31 2.5 15 5.19 15 8.5V10" stroke="currentColor" strokeWidth="1.4" />
    <rect x="2" y="9.5" width="3" height="5.5" stroke="currentColor" strokeWidth="1.4" />
    <rect x="13" y="9.5" width="3" height="5.5" stroke="currentColor" strokeWidth="1.4" />
  </svg>
);

export const TapeRecordIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <rect x="2" y="4" width="14" height="10" stroke="currentColor" strokeWidth="1.4" />
    <circle cx="6" cy="9" r="1.8" stroke="currentColor" strokeWidth="1.3" />
    <circle cx="12" cy="9" r="1.8" stroke="currentColor" strokeWidth="1.3" />
    <path d="M6 11H12" stroke="currentColor" strokeWidth="1.2" />
  </svg>
);

export const PlayIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <polygon points="5,3.5 14.5,9 5,14.5" stroke="currentColor" strokeWidth="1.4" fill="none" />
  </svg>
);

export const StopIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <rect x="4.5" y="4.5" width="9" height="9" stroke="currentColor" strokeWidth="1.5" fill="currentColor" />
  </svg>
);

export const SlidersIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <path d="M4 3V15M9 3V15M14 3V15" stroke="currentColor" strokeWidth="1.3" />
    <rect x="2.5" y="5" width="3" height="2.5" fill="currentColor" />
    <rect x="7.5" y="10.5" width="3" height="2.5" fill="#C86D44" />
    <rect x="12.5" y="6.5" width="3" height="2.5" fill="currentColor" />
  </svg>
);

export const DiagnosticsIcon: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 18 18" fill="none" className={className} aria-hidden="true">
    <rect x="2" y="3" width="14" height="12" stroke="currentColor" strokeWidth="1.4" />
    <path d="M4 10H6.5L8 6.5L10 12L11.5 9H14" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const PlusIcon: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className} aria-hidden="true">
    <path d="M8 3V13M3 8H13" stroke="currentColor" strokeWidth="1.5" />
  </svg>
);

export const EditIcon: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className} aria-hidden="true">
    <path d="M3 13H6L13 6L10 3L3 10V13Z" stroke="currentColor" strokeWidth="1.3" />
    <path d="M8.5 4.5L11.5 7.5" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const TrashIcon: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className} aria-hidden="true">
    <path d="M3 4.5H13M6 4.5V3H10V4.5M4.5 4.5V13.5H11.5V4.5" stroke="currentColor" strokeWidth="1.3" />
    <path d="M6.8 7V11M9.2 7V11" stroke="currentColor" strokeWidth="1.2" />
  </svg>
);

export const MinimizeIcon: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" className={className} aria-hidden="true">
    <path d="M2.5 7.5H11.5" stroke="currentColor" strokeWidth="1.4" />
  </svg>
);

export const MaximizeIcon: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" className={className} aria-hidden="true">
    <rect x="2.5" y="2.5" width="9" height="9" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const RestoreIcon: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" className={className} aria-hidden="true">
    <rect x="2" y="4.5" width="7.5" height="7.5" stroke="currentColor" strokeWidth="1.3" />
    <path d="M4.5 4.5V2H12V9.5H9.5" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const CloseIcon: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 14 14" fill="none" className={className} aria-hidden="true">
    <path d="M3 3L11 11M11 3L3 11" stroke="currentColor" strokeWidth="1.4" />
  </svg>
);
