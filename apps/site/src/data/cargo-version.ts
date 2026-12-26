const SECTION_HEADER_RE = /^\s*\[([^\]]+)\]\s*(?:#.*)?$/;
const VERSION_LINE_RE = /^\s*version\s*=\s*(?:"([^"]+)"|'([^']+)')\s*(?:#.*)?$/;

export function parseCargoWorkspaceVersion(toml: string): string {
  const lines = toml.split(/\r?\n/);
  let inWorkspacePackage = false;
  let foundSection = false;

  for (const line of lines) {
    const headerMatch = SECTION_HEADER_RE.exec(line);
    if (headerMatch !== null) {
      const sectionName = headerMatch[1]?.trim();
      inWorkspacePackage = sectionName === 'workspace.package';
      if (inWorkspacePackage) {
        foundSection = true;
      }
      continue;
    }

    if (!inWorkspacePackage) {
      continue;
    }

    const versionMatch = VERSION_LINE_RE.exec(line);
    if (versionMatch !== null) {
      const rawVersion = versionMatch[1] ?? versionMatch[2] ?? '';
      const trimmed = rawVersion.trim();
      if (trimmed.length === 0) {
        throw new Error('Empty version in Cargo.toml [workspace.package] section.');
      }
      return trimmed;
    }
  }

  if (!foundSection) {
    throw new Error('Missing [workspace.package] section in Cargo.toml.');
  }

  throw new Error('Missing version field in Cargo.toml [workspace.package] section.');
}
