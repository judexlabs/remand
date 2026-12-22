/** Supported independent release target identifiers. */
export type TargetKey = "cli" | "lint";

/** Pointer to a string version field inside a JSON manifest file. */
export interface ManifestTarget {
  path: string;
  jsonPath: readonly string[];
}

/** Declarative specification for one independently releasable Remand target. */
export interface ReleaseTarget {
  key: TargetKey;
  packageName: string;
  changelogPath: string;
  cargoManifestPath?: string | undefined;
  includePaths: readonly string[];
  jsonManifests: readonly ManifestTarget[];
  isLatestGithubRelease: boolean;
}

/** Default Git branch permitted for non-override releases. */
export const DEFAULT_BRANCH = "release";

/** Canonical configuration for both `cli` and `lint` release targets. */
export const RELEASE_TARGETS: Readonly<Record<TargetKey, ReleaseTarget>> = {
  cli: {
    key: "cli",
    packageName: "remand",
    changelogPath: "CHANGELOG.md",
    cargoManifestPath: "Cargo.toml",
    includePaths: [
      "crates/**",
      "catalog/**",
      "plugins/remand/**",
      ".agents/plugins/marketplace.json",
      ".claude-plugin/marketplace.json",
      "Cargo.toml",
    ],
    jsonManifests: [
      {
        path: "plugins/remand/.antigravity-plugin/plugin.json",
        jsonPath: ["version"],
      },
      {
        path: "plugins/remand/.claude-plugin/plugin.json",
        jsonPath: ["version"],
      },
      {
        path: "plugins/remand/.codex-plugin/plugin.json",
        jsonPath: ["version"],
      },
      {
        path: ".agents/plugins/marketplace.json",
        jsonPath: ["version"],
      },
      {
        path: ".agents/plugins/marketplace.json",
        jsonPath: ["plugins", "0", "version"],
      },
      {
        path: ".claude-plugin/marketplace.json",
        jsonPath: ["version"],
      },
      {
        path: ".claude-plugin/marketplace.json",
        jsonPath: ["plugins", "0", "version"],
      },
    ],
    isLatestGithubRelease: true,
  },
  lint: {
    key: "lint",
    packageName: "@judexlabs/remand-lint",
    changelogPath: "packages/remand-lint/CHANGELOG.md",
    includePaths: ["packages/remand-lint/**", "catalog/**"],
    jsonManifests: [
      {
        path: "packages/remand-lint/package.json",
        jsonPath: ["version"],
      },
    ],
    isLatestGithubRelease: false,
  },
};

/** Resolve a release target by short key (`cli` | `lint`) or published package name. */
export function resolveReleaseTarget(keyOrPackageName: string): ReleaseTarget {
  const normalized = keyOrPackageName.trim();

  const target = Object.values(RELEASE_TARGETS).find(
    (candidate) => candidate.key === normalized || candidate.packageName === normalized,
  );

  if (target === undefined) {
    throw new Error(`Unknown release target: ${keyOrPackageName}. Expected cli or lint.`);
  }

  return target;
}
