import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import server, { applySecurityHeaders, SECURITY_HEADERS } from './server.ts';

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

  it('contains no /api/versions handler in server.ts', () => {
    const source = readFileSync(resolve(process.cwd(), 'src/server.ts'), 'utf8');

    expect(source).not.toContain('/api/versions');
    expect(source).not.toContain('handleVersionsRequest');
  });
});
