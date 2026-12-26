import { resolveUpstreamCount } from '@/lib/upstream-markdown';

export interface UpstreamCountProps {
  readonly source: 'remand';
  readonly metric: 'rules' | 'mcpTools' | 'remandBuiltInRules' | 'remandLintRules';
}

export function UpstreamCount({ source, metric }: UpstreamCountProps) {
  const count = resolveUpstreamCount(source, metric);

  return <span className="tabular-nums">{count}</span>;
}
