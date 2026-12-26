import { DocsBadge, type DocsBadgeVariant } from '@/components/rubric/docs/docs-badge';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import type { Locale } from '@/i18n/locales';
import { getRuleIndexHeaders, renderRuleIndexRows } from '@/lib/upstream-markdown';

export interface RuleIndexTableProps {
  readonly source: 'remand';
  readonly locale?: Locale;
}

function getBadgeVariant(label: string): DocsBadgeVariant {
  if (label === 'ESCALATE_TO_HUMAN') {
    return 'danger';
  }

  if (label === 'FIX') {
    return 'caution';
  }

  if (label === 'LOWER_RATCHET') {
    return 'note';
  }

  return 'default';
}

export function RuleIndexTable({ source, locale = 'en' }: RuleIndexTableProps) {
  const headers = getRuleIndexHeaders(source, locale);
  const rows = renderRuleIndexRows(source, locale);
  const regionLabel = locale === 'zh-cn' ? 'Remand 规则索引表' : 'Remand rule index table';

  return (
    <div
      tabIndex={0}
      role="region"
      aria-label={regionLabel}
      className="my-5 overflow-x-auto rounded-xl border border-border bg-card focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring [&_[data-slot=table-container]]:overflow-visible"
    >
      <Table className="my-0 min-w-[600px]">
        <TableHeader className="bg-muted/40">
          <TableRow>
            {headers.map((header) => (
              <TableHead
                key={header}
                className="px-3.5 py-2.5 font-mono text-xs font-semibold text-foreground"
              >
                {header}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={row.id}>
              <TableCell className="px-3.5 py-2.5">
                <a
                  href={row.href}
                  className="text-foreground underline decoration-muted-foreground underline-offset-4 hover:decoration-foreground"
                >
                  <code>{row.id}</code>
                </a>
              </TableCell>
              <TableCell className="px-3.5 py-2.5">
                <code>{row.groupOrDomain}</code>
              </TableCell>
              <TableCell className="px-3.5 py-2.5">
                <code>{row.meta}</code>
              </TableCell>
              <TableCell className="px-3.5 py-2.5">
                <DocsBadge text={row.badgeOrAction} variant={getBadgeVariant(row.badgeOrAction)} />
              </TableCell>
              <TableCell className="px-3.5 py-2.5">
                <code>{row.scopeOrLanguages}</code>
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
