declare const __REMAND_CLI_VERSION__: string;

declare module '*.css';

declare module '*.vue' {
  import type { DefineComponent } from 'vue';
  const component: DefineComponent<Record<string, unknown>, Record<string, unknown>, unknown>;
  export default component;
}

declare module '*.css?url' {
  const src: string;

  export default src;
}

interface ImportMeta {
  readonly glob: {
    <T>(pattern: string, options: { readonly eager: true }): Record<string, T>;
    <T>(pattern: string, options?: { readonly eager?: false }): Record<string, () => Promise<T>>;
  };
}
