import { describe, expect, it } from "vite-plus/test";
import { classifyCommits } from "../commits.ts";

describe("classifyCommits", () => {
  it("recommends minor for breaking or feat commits on 0.x versions", () => {
    const breaking = classifyCommits(
      [{ sha: "a", subject: "fix!: tighten exit codes", body: "" }],
      "0.1.0",
    );
    expect(breaking.visibleCount).toBe(1);
    expect(breaking.hasBreaking).toBe(true);
    expect(breaking.recommendedBump).toBe("minor");

    const footerBreaking = classifyCommits(
      [{ sha: "b", subject: "refactor: change receipt schema", body: "BREAKING CHANGE: v2" }],
      "0.1.0",
    );
    expect(footerBreaking.hasBreaking).toBe(true);
    expect(footerBreaking.recommendedBump).toBe("minor");

    const feat = classifyCommits(
      [{ sha: "c", subject: "feat(cli): add install script", body: "" }],
      "0.1.0",
    );
    expect(feat.hasFeature).toBe(true);
    expect(feat.recommendedBump).toBe("minor");
  });

  it("recommends major for breaking commits on >=1.0.0 and patch for non-feature visible commits", () => {
    const major = classifyCommits(
      [{ sha: "a", subject: "feat!: remove legacy flag", body: "" }],
      "1.0.0",
    );
    expect(major.recommendedBump).toBe("major");

    const patch = classifyCommits(
      [
        { sha: "b", subject: "fix: handle empty diff", body: "" },
        { sha: "c", subject: "chore(deps): bump tree-sitter", body: "" },
        { sha: "d", subject: "chore: update scripts", body: "" },
        { sha: "e", subject: "ci: adjust cache key", body: "" },
      ],
      "0.1.0",
    );
    expect(patch.visibleCount).toBe(2);
    expect(patch.skippedSubjects).toEqual(["chore: update scripts", "ci: adjust cache key"]);
    expect(patch.recommendedBump).toBe("patch");
  });

  it("returns null recommendedBump when no visible commits exist", () => {
    const summary = classifyCommits(
      [
        { sha: "a", subject: "chore(release): remand@0.1.0", body: "" },
        { sha: "b", subject: "test: add fixture", body: "" },
      ],
      "0.1.0",
    );
    expect(summary.visibleCount).toBe(0);
    expect(summary.recommendedBump).toBeNull();
  });
});
