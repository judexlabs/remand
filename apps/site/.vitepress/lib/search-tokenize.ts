export function tokenizeCjkAndLatin(text: string): string[] {
  const tokenSegmentRe = /\p{Script=Han}+|[\p{Script=Latin}\p{Number}]+/gu;
  const hanSegmentRe = /^\p{Script=Han}+$/u;
  const normalized = text.toLowerCase();
  const tokens: string[] = [];

  for (const match of normalized.matchAll(tokenSegmentRe)) {
    const segment = match[0];

    if (hanSegmentRe.test(segment)) {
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
