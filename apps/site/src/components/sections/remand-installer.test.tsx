import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import { REMAND_INSTALL_TABS } from '@/data/remand-install';
import { RemandInstaller } from './remand-installer';

afterEach(() => {
  cleanup();
});

describe('RemandInstaller', () => {
  it('switches all 4 Remand install tabs with verbatim commands in English', () => {
    render(<RemandInstaller locale="en" />);

    expect(REMAND_INSTALL_TABS.map((tab) => tab.id)).toEqual(['binary', 'cargo', 'lint', 'mcp']);

    const tabList = screen.getByRole('tablist', { name: 'Remand installation methods' });

    expect(tabList.className.split(/\s+/)).not.toContain('h-8');
    expect(tabList.className).toContain('group-data-horizontal/tabs:h-auto');
    expect(tabList.className).toContain('flex-wrap');

    for (const tab of REMAND_INSTALL_TABS) {
      const trigger = screen.getByRole('tab', { name: tab.label });

      expect(trigger.className.split(/\s+/)).toContain('h-7');

      fireEvent.click(trigger);

      expect(trigger.getAttribute('aria-selected')).toBe('true');

      const panel = screen.getByRole('tabpanel', { name: tab.label });

      const commandRegion = within(panel).getByRole('region', {
        name: `${tab.label} install command`,
      });

      expect(commandRegion.tabIndex).toBe(0);
      expect(commandRegion.textContent).toContain(tab.command);

      const secondaryRegion = within(panel).getByRole('region', {
        name: `${tab.label} secondary command`,
      });

      expect(secondaryRegion.tabIndex).toBe(0);
      expect(secondaryRegion.textContent).toContain(tab.secondaryCommand ?? '');

      expect(within(panel).getByRole('button', { name: 'Copy command' })).toBeTruthy();
      expect(within(panel).getByRole('button', { name: 'Copy snippet' })).toBeTruthy();
    }

    const docsLink = screen.getByRole('link', { name: 'remand.judexlabs.com/docs' });

    expect(docsLink.getAttribute('href')).toBe('/docs');
  });

  it('renders localized Simplified Chinese installer controls while keeping commands verbatim', () => {
    render(<RemandInstaller locale="zh-cn" />);

    for (const tab of REMAND_INSTALL_TABS) {
      const trigger = screen.getByRole('tab', {
        name: new RegExp(tab.id === 'mcp' ? 'MCP' : tab.label),
      });

      fireEvent.click(trigger);
      expect(trigger.getAttribute('aria-selected')).toBe('true');

      const panel = screen.getByRole('tabpanel');
      const text = panel.textContent ?? '';

      expect(text).toContain(tab.command);
      expect(text).toContain(tab.secondaryCommand ?? '');
      expect(within(panel).getByRole('button', { name: '复制命令' })).toBeTruthy();
      expect(within(panel).getByRole('button', { name: '复制片段' })).toBeTruthy();
    }

    const docsLink = screen.getByRole('link', { name: 'remand.judexlabs.com/zh-cn/docs' });

    expect(docsLink.getAttribute('href')).toBe('/zh-cn/docs');
  });
});
