const UNUSED_PAGEFIND_UI_BASENAMES = new Set<string>([
  'pagefind-ui.js',
  'pagefind-ui.css',
  'pagefind-modular-ui.js',
  'pagefind-modular-ui.css',
  'pagefind-component-ui.js',
  'pagefind-component-ui.css',
  'pagefind-highlight.js',
]);

/**
 * Returns true when a Pagefind-generated file path is an unused prebuilt UI
 * or highlight asset that should be omitted from `dist/client/pagefind/`.
 */
export function isUnusedPagefindUiAsset(relativePath: string): boolean {
  const normalized = relativePath.replaceAll('\\', '/');
  const slashIndex = normalized.lastIndexOf('/');
  const basename = slashIndex === -1 ? normalized : normalized.slice(slashIndex + 1);

  return UNUSED_PAGEFIND_UI_BASENAMES.has(basename);
}
