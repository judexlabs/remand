import handler from '@tanstack/react-start/server-entry';

export const SECURITY_HEADERS: ReadonlyArray<readonly [string, string]> = [
  ['x-content-type-options', 'nosniff'],
  ['referrer-policy', 'strict-origin-when-cross-origin'],
  ['x-frame-options', 'DENY'],
];

export function applySecurityHeaders(response: Response): Response {
  const headers = new Headers(response.headers);

  for (const [name, value] of SECURITY_HEADERS) {
    if (!headers.has(name)) {
      headers.set(name, value);
    }
  }

  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

export function createFetchHandler(
  upstream: { fetch(request: Request): Promise<Response> | Response } = handler,
) {
  return {
    async fetch(request: Request): Promise<Response> {
      const url = new URL(request.url);

      if (url.pathname.length > 1 && url.pathname.endsWith('/')) {
        const normalizedPath = url.pathname.replace(/\/+$/, '') || '/';
        const location = `${url.origin}${normalizedPath}${url.search}`;

        return applySecurityHeaders(
          new Response(null, {
            status: 301,
            headers: { location },
          }),
        );
      }

      const response = await upstream.fetch(request);

      return applySecurityHeaders(response);
    },
  } satisfies ExportedHandler;
}

export default createFetchHandler();
