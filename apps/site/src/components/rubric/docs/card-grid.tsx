import { ArrowRight } from 'lucide-react';
import type { ReactElement, ReactNode } from 'react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { cn } from '@/lib/utils';

type RenderLinkFn = (props: {
  readonly href: string;
  readonly className: string;
  readonly children: ReactNode;
}) => ReactElement;

export interface DocsCardProps {
  readonly title: string;
  readonly description?: string;
  readonly icon?: ReactNode;
  readonly href?: string;
  readonly renderLink?: RenderLinkFn;
  readonly children?: ReactNode;
  readonly className?: string;
}

export interface DocsCardGridProps {
  readonly children?: ReactNode;
  readonly className?: string;
}

const LINK_WRAPPER_CLASS =
  'group/docs-card block rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background';

export function DocsCard({
  title,
  description,
  icon,
  href,
  renderLink,
  children,
  className,
}: DocsCardProps): ReactElement {
  const isLinked = href !== undefined;
  const cardBody = (
    <Card
      className={cn(
        'h-full',
        isLinked &&
          'transition-[border-color,background-color] duration-[var(--duration-fast)] ease-[var(--ease-out)] group-hover/docs-card:border-foreground/30 group-hover/docs-card:bg-muted/35',
        className,
      )}
    >
      <CardHeader className="gap-2">
        {icon !== undefined ? (
          <div className="flex size-8 items-center justify-center rounded-md border border-border bg-muted/60 text-foreground [&_svg]:size-4">
            {icon}
          </div>
        ) : null}
        <CardTitle className="flex items-center justify-between gap-2">
          <h3 className="m-0 border-0 p-0 text-[inherit] leading-[inherit] font-[inherit]">
            {title}
          </h3>
          {isLinked ? (
            <ArrowRight
              aria-hidden="true"
              className="size-3.5 shrink-0 text-muted-foreground transition-transform duration-[var(--duration-fast)] ease-[var(--ease-out)] group-hover/docs-card:translate-x-0.5 group-hover/docs-card:text-foreground"
            />
          ) : null}
        </CardTitle>
        {description !== undefined ? <CardDescription>{description}</CardDescription> : null}
      </CardHeader>
      {children !== undefined && children !== null ? <CardContent>{children}</CardContent> : null}
    </Card>
  );

  if (href === undefined) {
    return cardBody;
  }

  if (renderLink !== undefined) {
    return renderLink({ href, className: LINK_WRAPPER_CLASS, children: cardBody });
  }

  return (
    <a href={href} className={LINK_WRAPPER_CLASS}>
      {cardBody}
    </a>
  );
}

export function DocsCardGrid({ children, className }: DocsCardGridProps): ReactElement {
  return (
    <div data-slot="docs-card-grid" className={cn('my-5 grid gap-3 sm:grid-cols-2', className)}>
      {children}
    </div>
  );
}
