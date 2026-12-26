declare module '*.mdx' {
  import type { MDXComponents } from 'mdx/types';
  import type { ComponentType } from 'react';
  import type { TocEntry } from '@/lib/remark-toc';

  export interface MdxFrontmatter {
    readonly title: string;
    readonly description: string;
    readonly [key: string]: unknown;
  }

  export interface MdxContentProps {
    readonly components?: MDXComponents;
  }

  const MDXContent: ComponentType<MdxContentProps>;
  export const frontmatter: MdxFrontmatter;
  export const toc: readonly TocEntry[];
  export default MDXContent;
}
