import { REMAND_SITE_DATA } from '../data/site-data.ts';

const SITE_URL = 'https://remand.judexlabs.com';
const ORG_HOME_URL = 'https://judexlabs.com';
const DOCS_URL = `${SITE_URL}/docs`;

export const SITE_CONFIG = {
  siteUrl: SITE_URL,
  orgHomeUrl: ORG_HOME_URL,
  inquestUrl: 'https://inquest.judexlabs.com',
  docketUrl: 'https://docket.judexlabs.com',
  rubricUrl: 'https://rubric.judexlabs.com',
  privacyUrl: `${ORG_HOME_URL}/privacy`,
  privacyExtensionUrl: `${ORG_HOME_URL}/privacy/inquest`,
  docsUrl: DOCS_URL,
  docsLlmsUrl: `${SITE_URL}/llms.txt`,
  repoUrl: 'https://github.com/judexlabs/remand',
  githubOrgUrl: 'https://github.com/judexlabs',
  installScriptUrl: REMAND_SITE_DATA.installScriptUrl,
  changelogUrl: REMAND_SITE_DATA.changelogUrl,
  charterUrl: 'https://github.com/judexlabs/.github/blob/release/CHARTER.md',
  charterZhUrl: 'https://github.com/judexlabs/.github/blob/release/CHARTER.zh-CN.md',
  emails: {
    privacy: 'privacy@judexlabs.com',
    support: 'support@judexlabs.com',
    social: 'social@judexlabs.com',
  },
  cliVersion: REMAND_SITE_DATA.cliVersion,
  lintVersion: REMAND_SITE_DATA.lintVersion,
  lintPackageName: '@judexlabs/remand-lint',
} as const;
