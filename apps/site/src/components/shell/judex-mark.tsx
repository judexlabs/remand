import {
  JUDEX_MARK_ACCENT_PATH,
  JUDEX_MARK_PRIMARY_PATH,
  JUDEX_MARK_VIEWBOX,
} from '@/lib/brand-mark';

export interface JudexMarkProps {
  readonly size?: number;
  readonly className?: string;
  readonly label?: string;
}

export function JudexMark({ size = 24, className, label }: JudexMarkProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox={JUDEX_MARK_VIEWBOX}
      fill="none"
      className={className}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      <path d={JUDEX_MARK_PRIMARY_PATH} className="fill-foreground" />
      <path d={JUDEX_MARK_ACCENT_PATH} className="fill-[#D93829] dark:fill-[#EA5444]" />
    </svg>
  );
}
