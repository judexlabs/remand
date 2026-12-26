import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import server, { applySecurityHeaders, createFetchHandler, SECURITY_HEADERS } from './server.ts';

describe('server fetch handler', () => {
  it('redirects trailing slashes with 301 while preserving query strings and applying security headers', async () => {
    const response = await server.fetch(
      new Request('https://remand.judexlabs.com/docs/rules/?tab=all&v=1'),
    );

    expect(response.status).toBe(301);
    expect(response.headers.get('location')).toBe(
      'https://remand.judexlabs.com/docs/rules?tab=all&v=1',
    );
    for (const [name, value] of SECURITY_HEADERS) {
      expect(response.headers.get(name)).toBe(value);
    }
  });

  it('collapses repeated trailing slashes cleanly on root-adjacent paths', async () => {
    const response = await server.fetch(new Request('https://remand.judexlabs.com/zh-cn///'));

    expect(response.status).toBe(301);
    expect(response.headers.get('location')).toBe('https://remand.judexlabs.com/zh-cn');
  });

  it('preserves existing headers when applying default security headers', () => {
    const response = applySecurityHeaders(
      new Response('ok', {
        headers: {
          'x-frame-options': 'SAMEORIGIN',
        },
      }),
    );

    expect(response.headers.get('x-frame-options')).toBe('SAMEORIGIN');
    expect(response.headers.get('x-content-type-options')).toBe('nosniff');
    expect(response.headers.get('referrer-policy')).toBe('strict-origin-when-cross-origin');
  });

  it('passes non-trailing-slash requests through to upstream while preserving responses and filling missing security headers', async () => {
    const seenUrls: string[] = [];
    const responses = [
      new Response('docs payload', {
        status: 201,
        headers: {
          'content-type': 'text/plain; charset=utf-8',
          'x-custom': 'preserved',
          'x-frame-options': 'SAMEORIGIN',
        },
      }),
      new Response('plain payload', {
        status: 200,
        headers: {
          'x-custom': 'filled',
        },
      }),
    ];
    const upstream = {
      fetch(request: Request): Response {
        seenUrls.push(request.url);
        return responses.shift() ?? new Response('unexpected', { status: 500 });
      },
    };
    const app = createFetchHandler(upstream);

    const preservedResponse = await app.fetch(new Request('https://remand.judexlabs.com/docs'));
    expect(preservedResponse.status).toBe(201);
    expect(await preservedResponse.text()).toBe('docs payload');
    expect(preservedResponse.headers.get('content-type')).toBe('text/plain; charset=utf-8');
    expect(preservedResponse.headers.get('x-custom')).toBe('preserved');
    expect(preservedResponse.headers.get('x-frame-options')).toBe('SAMEORIGIN');
    expect(preservedResponse.headers.get('x-content-type-options')).toBe('nosniff');
    expect(preservedResponse.headers.get('referrer-policy')).toBe(
      'strict-origin-when-cross-origin',
    );

    const filledResponse = await app.fetch(new Request('https://remand.judexlabs.com/docs/rules'));
    expect(filledResponse.status).toBe(200);
    expect(await filledResponse.text()).toBe('plain payload');
    expect(filledResponse.headers.get('x-custom')).toBe('filled');
    for (const [name, value] of SECURITY_HEADERS) {
      expect(filledResponse.headers.get(name)).toBe(value);
    }

    expect(seenUrls).toEqual([
      'https://remand.judexlabs.com/docs',
      'https://remand.judexlabs.com/docs/rules',
    ]);
  });

  it('contains no /api/versions handler in server.ts', () => {
    const source = readFileSync(resolve(process.cwd(), 'src/server.ts'), 'utf8');

    expect(source).not.toContain('/api/versions');
    expect(source).not.toContain('handleVersionsRequest');
  });
});
