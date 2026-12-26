import { resolveProductVersion } from '@/lib/upstream-markdown';

export interface ProductVersionProps {
  readonly product: 'remand';
  readonly artifact?: 'cli' | 'lint';
}

export function ProductVersion({ product, artifact }: ProductVersionProps) {
  const version = resolveProductVersion(product, artifact);

  return <span className="tabular-nums">{version}</span>;
}
