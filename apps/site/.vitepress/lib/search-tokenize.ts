const TOKEN_SEGMENT_RE = /\p{Script=Han}+|[\p{Script=Latin}\p{Number}]+/gu;
const HAN_SEGMENT_RE = /^\p{Script=Han}+$/u;

export function tokenizeCjkAndLatin(text: string): string[] {
  const normalized = text.toLowerCase();
  const tokens: string[] = [];

  for (const match of normalized.matchAll(TOKEN_SEGMENT_RE)) {
    const segment = match[0];

    if (HAN_SEGMENT_RE.test(segment)) {
      const chars = Array.from(segment);

      for (let index = 0; index < chars.length; index += 1) {
        const current = chars[index];
        if (current !== undefined) {
          tokens.push(current);
        }

        const next = chars[index + 1];
        if (current !== undefined && next !== undefined) {
          tokens.push(`${current}${next}`);
        }
      }
      continue;
    }

    tokens.push(segment);
  }

  return tokens;
}
