import { compareSemver, tryParseSemver } from "./semver.ts";

const PACKAGE_NAME_PATTERN = /^(@[a-z0-9-~][a-z0-9-._~]*\/)?[a-z0-9-~][a-z0-9-._~]*$/;

/** Parse a `<package>@<semver>` Git tag without throwing; returns null on mismatch. */
export function parsePackageTag(tag: string): { packageName: string; version: string } | null {
  const separatorIndex = tag.lastIndexOf("@");

  if (separatorIndex <= 0) {
    return null;
  }

  const packageName = tag.slice(0, separatorIndex);

  if (!PACKAGE_NAME_PATTERN.test(packageName)) {
    return null;
  }

  const version = tag.slice(separatorIndex + 1);

  if (tryParseSemver(version) === null) {
    return null;
  }

  return {
    packageName,
    version,
  };
}

/** Return the highest SemVer tag for a specific package name, or null if none exist. */
export function findLatestPackageTag(tags: readonly string[], packageName: string): string | null {
  let latest: { tag: string; version: string } | null = null;

  for (const tag of tags) {
    const parsed = parsePackageTag(tag);

    if (parsed !== null && parsed.packageName === packageName) {
      if (latest === null || compareSemver(parsed.version, latest.version) > 0) {
        latest = { tag, version: parsed.version };
      }
    }
  }

  return latest === null ? null : latest.tag;
}
