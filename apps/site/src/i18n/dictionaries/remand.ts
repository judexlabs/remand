import { SITE_CONFIG } from '@/config/site';
import { REMAND_SITE_DATA } from '@/data/site-data';
import type { Locale } from '@/i18n/locales';

const ruleCount = REMAND_SITE_DATA.rules.length;
const stackCount = REMAND_SITE_DATA.supportedStacks.length;
const mcpToolCount = REMAND_SITE_DATA.mcpTools.length;

export interface RemandDictionary {
  readonly metaTitle: string;
  readonly metaDescription: string;
  readonly hero: {
    readonly heading: string;
    readonly lead: string;
    readonly installCta: string;
    readonly docsCta: string;
    readonly metaLine: string;
  };
  readonly protocol: {
    readonly heading: string;
    readonly leadBeforeCode: string;
    readonly leadCode: string;
    readonly leadAfterCode: string;
    readonly terminalCommand: string;
    readonly terminalExit: string;
    readonly sampleAria: string;
    readonly exitCodes: {
      readonly '0': { readonly label: string; readonly meaning: string };
      readonly '1': { readonly label: string; readonly meaning: string };
      readonly '2': { readonly label: string; readonly meaning: string };
      readonly '3': { readonly label: string; readonly meaning: string };
    };
  };
  readonly capabilities: {
    readonly heading: string;
    readonly pillars: {
      readonly 'RMD-CFG-001': {
        readonly badge: string;
        readonly title: string;
        readonly body: string;
      };
      readonly 'managed-tools': {
        readonly badge: string;
        readonly title: string;
        readonly body: string;
      };
      readonly 'RMD-RAT-001..002': {
        readonly badge: string;
        readonly title: string;
        readonly body: string;
      };
      readonly 'catalog-and-mcp': {
        readonly badge: string;
        readonly title: string;
        readonly body: string;
      };
    };
    readonly stacksHeading: string;
    readonly stackColumns: {
      readonly stack: string;
      readonly linter: string;
      readonly formatter: string;
      readonly source: string;
      readonly guards: string;
    };
    readonly treeSitterGuardsLabel: string;
  };
  readonly install: {
    readonly heading: string;
    readonly leadBeforeCli: string;
    readonly cliCode: string;
    readonly leadBetween: string;
    readonly lintCode: string;
    readonly leadAfterLint: string;
    readonly docsNavAria: string;
    readonly docsLinks: {
      readonly overview: string;
      readonly rules: string;
      readonly config: string;
      readonly mcp: string;
    };
  };
  readonly installer: {
    readonly tabsAria: string;
    readonly copyCommand: string;
    readonly copySnippet: string;
    readonly tabCommandAriaSuffix: string;
    readonly tabSecondaryAriaSuffix: string;
    readonly footerNotice: string;
    readonly docsLinkLabel: string;
    readonly tabs: {
      readonly binary: {
        readonly label: string;
        readonly commandLabel: string;
        readonly secondaryLabel: string;
        readonly note: string;
      };
      readonly cargo: {
        readonly label: string;
        readonly commandLabel: string;
        readonly secondaryLabel: string;
        readonly note: string;
      };
      readonly lint: {
        readonly label: string;
        readonly commandLabel: string;
        readonly secondaryLabel: string;
        readonly note: string;
      };
      readonly mcp: {
        readonly label: string;
        readonly commandLabel: string;
        readonly secondaryLabel: string;
        readonly note: string;
      };
    };
  };
}

export const REMAND_DICTIONARY: Readonly<Record<Locale, RemandDictionary>> = {
  en: {
    metaTitle: 'Remand — Standalone Agent-First Lint & Format Gate | Judex Labs',
    metaDescription:
      'Layer diff-aware Tree-sitter guards, unidirectional entropy ratchets, and an 8-tool stdio MCP server on native Vite+, Oxlint, Oxfmt, and Clippy configs — with managed ~/.remand/tools/ fallback and custom language packs.',
    hero: {
      heading: 'The standalone agent-first lint & format gate.',
      lead: 'Keep your repo-native Vite+, Oxlint, Oxfmt, and Clippy configs in sync with your editor (or fall back to pinned engines in ~/.remand/tools/). Remand blocks inline suppressions, weakened configs, test tampering, and entropy creep using diff-aware Tree-sitter guards and unidirectional ratchets.',
      installCta: 'Install Remand',
      docsCta: 'Read Remand Docs',
      metaLine: `${SITE_CONFIG.cliVersion} · MIT · ${ruleCount} rules · ${stackCount} stacks + custom · Managed tools · ${mcpToolCount} MCP tools`,
    },
    protocol: {
      heading: 'Deterministic verdicts. Clear stop signals.',
      leadBeforeCode: 'Every diagnostic carries canonical ',
      leadCode: 'Why / Fix / Do NOT',
      leadAfterCode: ' guidance across Compact, JSON schema v2, SARIF 2.1.0, and stdio MCP output.',
      terminalCommand: 'remand check --mode agent',
      terminalExit: 'exit 2',
      sampleAria: 'Sample remand check verdict output',
      exitCodes: {
        '0': { label: 'PASS', meaning: 'No blocking diagnostics found.' },
        '1': {
          label: 'FIX / LOWER_RATCHET',
          meaning:
            'Fix reported source defects, run remand check --fix / remand fmt, or run remand ratchet sync.',
        },
        '2': {
          label: 'ESCALATE_TO_HUMAN',
          meaning: 'Stop immediately and ask a human before touching locked files or suppressions.',
        },
        '3': {
          label: 'Operational Error',
          meaning:
            'Invalid CLI flags, unknown rule ID, malformed config, git error, or runner crash.',
        },
      },
    },
    capabilities: {
      heading: 'Close the loop linters leave open.',
      pillars: {
        'RMD-CFG-001': {
          badge: 'RMD-CFG-001',
          title: 'Config-Lock Governance',
          body: 'Locks gate, compiler, manifest, and CI config files against weakening in default --mode agent while allowing strict downward edits inside [ratchet.*].',
        },
        'managed-tools': {
          badge: 'native-first',
          title: 'Native-First JS/TS & Managed Fallback',
          body: 'Runs repo-native Vite+/Oxlint/Oxfmt (or custom lint_command/fmt_command) first, falls back to pinned engines in ~/.remand/tools/ with SRI verification, and supports declarative [languages.<id>] packs.',
        },
        'RMD-RAT-001..002': {
          badge: 'RMD-RAT-001..002',
          title: 'Unidirectional Entropy Ratchets',
          body: 'Tracks legacy debt across 5 baseline tables (file lines, directory size, waivers, rust unwrap, ts any). Baselines only tighten downward via remand ratchet sync.',
        },
        'catalog-and-mcp': {
          badge: `${ruleCount} rules · ${mcpToolCount} MCP tools`,
          title: 'Tree-sitter Guards, @judexlabs/remand-lint & MCP',
          body: `Audits diffs for suppressions, deleted assertions, fixed sleeps, silent errors, and non-contract comments — paired with ${mcpToolCount} stdio MCP tools (6 read-only, 2 idempotent mutating).`,
        },
      },
      stacksHeading: 'Supported Stacks',
      stackColumns: {
        stack: 'Stack',
        linter: 'Linter',
        formatter: 'Formatter',
        source: 'Tool Source',
        guards: 'Guards / Plugin',
      },
      treeSitterGuardsLabel: 'Tree-sitter guards',
    },
    install: {
      heading: 'Install Remand.',
      leadBeforeCli: 'Shipped as two independent MIT-licensed artifacts: ',
      cliCode: 'remand',
      leadBetween: ' (CLI + MCP server) and ',
      lintCode: '@judexlabs/remand-lint',
      leadAfterLint: ' (15 JS/TS rules).',
      docsNavAria: 'Remand documentation',
      docsLinks: {
        overview: 'Remand Overview',
        rules: `${ruleCount} Canonical Rules`,
        config: 'remand.toml Reference',
        mcp: 'MCP & Agent Plugins',
      },
    },
    installer: {
      tabsAria: 'Remand installation methods',
      copyCommand: 'Copy command',
      copySnippet: 'Copy snippet',
      tabCommandAriaSuffix: 'install command',
      tabSecondaryAriaSuffix: 'secondary command',
      footerNotice: 'MIT-licensed · SHA256SUMS.txt verified · zero Judex Labs telemetry',
      docsLinkLabel: 'remand.judexlabs.com/docs',
      tabs: {
        binary: {
          label: 'macOS / Linux',
          commandLabel: 'Prebuilt binary installer',
          secondaryLabel: 'Initialize repository',
          note: 'Verifies SHA256SUMS.txt automatically. Windows x86_64 .zip archives are attached to each remand@* GitHub Release.',
        },
        cargo: {
          label: 'Cargo',
          commandLabel: 'Install from crates.io',
          secondaryLabel: 'Sync tools & run full gate',
          note: 'Requires Rust >= 1.88.',
        },
        lint: {
          label: 'JS / TS Lint',
          commandLabel: 'Install deep rule plugin',
          secondaryLabel: 'Vite+ / Oxlint preset',
          note: 'Ships 15 deep JS/TS rules for Vite+/Oxlint and ESLint v9+; remand also auto-bundles @judexlabs/remand-lint inside ~/.remand/tools/ and supersedes overlapping Tree-sitter checks.',
        },
        mcp: {
          label: 'MCP & Plugins',
          commandLabel: 'Install plugin for Antigravity, Claude Code, or Codex',
          secondaryLabel: 'Generic MCP Client (stdio)',
          note: 'Stdio JSON-RPC 2.0 server exposing 8 tools (6 read-only: remand_check, remand_lint, remand_diff_audit, remand_ratchet_status, remand_tools_status, remand_explain_rule; 2 mutating: remand_fmt, remand_fix).',
        },
      },
    },
  },
  'zh-cn': {
    metaTitle: 'Remand — 独立运行的 Agent 优先静态校验与格式化门禁 | Judex Labs',
    metaDescription:
      '在原生 Vite+、Oxlint、Oxfmt 与 Clippy 配置之上叠加基于 diff 的 Tree-sitter 守卫、单向熵棘轮与 8 工具 stdio MCP 服务，并提供隔离的 ~/.remand/tools/ 托管回退与自定义语言扩展。',
    hero: {
      heading: '独立运行的 Agent 优先静态校验与格式化门禁。',
      lead: '优先复用仓库原生的 Vite+、Oxlint、Oxfmt 与 Clippy 配置（与编辑器保持一致），缺少原生 JS/TS 配置时自动回退至 ~/.remand/tools/ 中的固定版本引擎。Remand 通过基于 diff 的 Tree-sitter 完整性守卫与单向熵棘轮，拦截行内豁免、配置弱化、测试篡改与熵增。',
      installCta: '安装 Remand',
      docsCta: '阅读 Remand 文档',
      metaLine: `${SITE_CONFIG.cliVersion} · MIT · ${ruleCount} 条规则 · ${stackCount} 种栈 + 自定义 · 托管工具链 · ${mcpToolCount} 个 MCP 工具`,
    },
    protocol: {
      heading: '确定性裁决，清晰的停机信号。',
      leadBeforeCode:
        '每条诊断均在 Compact、JSON schema v2、SARIF 2.1.0 与 stdio MCP 输出中附带规范的 ',
      leadCode: 'Why / Fix / Do NOT',
      leadAfterCode: ' 指引。',
      terminalCommand: 'remand check --mode agent',
      terminalExit: 'exit 2',
      sampleAria: 'remand check 裁决输出示例',
      exitCodes: {
        '0': { label: 'PASS', meaning: '无阻断性诊断。' },
        '1': {
          label: 'FIX / LOWER_RATCHET',
          meaning:
            '修复源码缺陷、运行 remand check --fix / remand fmt，或执行 remand ratchet sync。',
        },
        '2': {
          label: 'ESCALATE_TO_HUMAN',
          meaning: '立即停机并请求人工介入，不得擅自修改锁定配置或添加豁免。',
        },
        '3': {
          label: '运行错误',
          meaning: '排查无效 CLI 参数、未知规则 ID、配置语法错误、Git 错误或子进程崩溃。',
        },
      },
    },
    capabilities: {
      heading: '补全原生 Linter 留下的闭环缺口。',
      pillars: {
        'RMD-CFG-001': {
          badge: 'RMD-CFG-001',
          title: '配置锁定治理',
          body: '在默认的 --mode agent 下锁定门禁、编译器、清单与 CI 配置文件，防止被削弱；仅允许对 [ratchet.*] 执行严格向下收紧。',
        },
        'managed-tools': {
          badge: '原生优先',
          title: 'JS/TS 原生优先与托管回退',
          body: '优先运行仓库原生的 Vite+/Oxlint/Oxfmt（或自定义 lint_command/fmt_command），无原生配置时回退至 ~/.remand/tools/ 中经 SRI 校验的固定版本引擎，并支持声明式 [languages.<id>] 扩展。',
        },
        'RMD-RAT-001..002': {
          badge: 'RMD-RAT-001..002',
          title: '单向熵棘轮',
          body: '在 5 张基线表（文件行数、目录大小、存量豁免、Rust unwrap、TS any）中追踪技术债，基线只能通过 remand ratchet sync 单向收紧。',
        },
        'catalog-and-mcp': {
          badge: `${ruleCount} 条规则 · ${mcpToolCount} 个 MCP 工具`,
          title: 'Tree-sitter 守卫、@judexlabs/remand-lint 与 MCP',
          body: `审计 diff 中的行内豁免、删断言、固定睡眠、静默吞错与非契约注释，并配套 ${mcpToolCount} 个 stdio MCP 工具（6 个只读 + 2 个幂等写入）。`,
        },
      },
      stacksHeading: '支持的语言栈',
      stackColumns: {
        stack: '语言栈',
        linter: 'Linter',
        formatter: 'Formatter',
        source: '工具来源',
        guards: '守卫 / 插件',
      },
      treeSitterGuardsLabel: 'Tree-sitter 守卫',
    },
    install: {
      heading: '安装 Remand。',
      leadBeforeCli: '以两个独立版本化的 MIT 许可产物发布：',
      cliCode: 'remand',
      leadBetween: '（CLI 与 MCP 服务）和 ',
      lintCode: '@judexlabs/remand-lint',
      leadAfterLint: '（15 条 JS/TS 规则）。',
      docsNavAria: 'Remand 文档导航',
      docsLinks: {
        overview: 'Remand 概览',
        rules: `${ruleCount} 条规范规则`,
        config: 'remand.toml 配置参考',
        mcp: 'MCP 与 Agent 插件',
      },
    },
    installer: {
      tabsAria: 'Remand 安装方式',
      copyCommand: '复制命令',
      copySnippet: '复制片段',
      tabCommandAriaSuffix: '安装命令',
      tabSecondaryAriaSuffix: '后续命令',
      footerNotice: 'MIT 许可 · SHA256SUMS.txt 校验 · 零 Judex Labs 遥测',
      docsLinkLabel: 'remand.judexlabs.com/zh-cn/docs',
      tabs: {
        binary: {
          label: 'macOS / Linux',
          commandLabel: '预编译二进制安装脚本',
          secondaryLabel: '初始化仓库',
          note: '自动校验 SHA256SUMS.txt。Windows x86_64 .zip 压缩包随每个 remand@* GitHub Release 一起发布。',
        },
        cargo: {
          label: 'Cargo',
          commandLabel: '从 crates.io 安装',
          secondaryLabel: '同步工具并运行完整门禁',
          note: '需要 Rust >= 1.88。',
        },
        lint: {
          label: 'JS / TS Lint',
          commandLabel: '安装深度规则插件',
          secondaryLabel: 'Vite+ / Oxlint 预设',
          note: '提供 15 条面向 Vite+/Oxlint 与 ESLint v9+ 的深度 JS/TS 规则；remand 也会在 ~/.remand/tools/ 中自动打包并启用该插件，自动取代重叠的 Tree-sitter 守卫。',
        },
        mcp: {
          label: 'MCP 与插件',
          commandLabel: '为 Antigravity、Claude Code 或 Codex 安装插件',
          secondaryLabel: '通用 MCP 客户端 (stdio)',
          note: 'stdio JSON-RPC 2.0 服务，暴露 8 个工具（6 个只读：remand_check、remand_lint、remand_diff_audit、remand_ratchet_status、remand_tools_status、remand_explain_rule；2 个幂等写入：remand_fmt、remand_fix）。',
        },
      },
    },
  },
};

export function getRemandDictionary(locale: Locale): RemandDictionary {
  return REMAND_DICTIONARY[locale];
}
