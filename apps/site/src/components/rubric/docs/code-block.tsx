import { isValidElement, type ComponentProps, type ReactElement, type ReactNode } from 'react';
import { CopyButton } from '@/components/rubric/docs/copy-button';
import { cn } from '@/lib/utils';

export interface CodeBlockProps extends ComponentProps<'pre'> {
  readonly 'data-title'?: string;
  readonly 'data-lang'?: string;
}

function extractTextContent(node: ReactNode): string {
  if (node === null || node === undefined || typeof node === 'boolean') {
    return '';
  }
  if (typeof node === 'string' || typeof node === 'number') {
    return String(node);
  }
  if (Array.isArray(node)) {
    return node.map(extractTextContent).join('');
  }
  if (isValidElement<{ readonly children?: ReactNode }>(node)) {
    return extractTextContent(node.props.children);
  }
  return '';
}

function extractLanguageFromChildren(node: ReactNode): string | undefined {
  if (!isValidElement<{ readonly className?: string }>(node)) {
    return undefined;
  }
  const className = node.props.className;
  if (typeof className !== 'string') {
    return undefined;
  }
  const match = /\blanguage-([a-zA-Z0-9_-]+)/.exec(className);
  return match?.[1];
}

export function CodeBlock({
  className,
  children,
  'data-title': dataTitle,
  'data-lang': dataLang,
  'aria-label': ariaLabel,
  ...preProps
}: CodeBlockProps): ReactElement {
  const codeText = extractTextContent(children).replace(/\r?\n$/, '');
  const lang = dataLang ?? extractLanguageFromChildren(children);
  const headerLabel = dataTitle ?? (lang !== undefined && lang !== 'text' ? lang : undefined);
  const regionLabel =
    ariaLabel ?? (headerLabel !== undefined ? `${headerLabel} code block` : 'Code block');

  return (
    <div
      data-slot="code-block"
      className="group/code-block relative my-5 overflow-hidden rounded-lg border border-border bg-muted/40"
    >
      {headerLabel !== undefined ? (
        <div
          data-slot="code-block-header"
          className="flex h-9 items-center justify-between gap-3 border-b border-border bg-muted/70 pr-1.5 pl-3.5"
        >
          <span className="truncate font-mono text-xs text-muted-foreground">{headerLabel}</span>
          <CopyButton text={codeText} />
        </div>
      ) : (
        <CopyButton text={codeText} variant="outline" className="absolute top-2 right-2 z-10" />
      )}
      <pre
        data-slot="code-block-pre"
        role="region"
        tabIndex={0}
        aria-label={regionLabel}
        data-title={dataTitle}
        data-lang={lang}
        className={cn(
          'rubric-scroll overflow-x-auto px-4 py-3.5 font-mono text-[0.8125rem] leading-6 text-foreground outline-none',
          'focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-inset',
          headerLabel === undefined && 'pr-12',
          className,
        )}
        {...preProps}
      >
        {children}
      </pre>
    </div>
  );
}
