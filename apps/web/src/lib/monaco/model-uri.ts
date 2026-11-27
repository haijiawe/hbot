/** Monaco model 的 URI 约定：`hbot:/src/main.ts`。 */

import * as monaco from 'monaco-editor'

export const MODEL_SCHEME = 'hbot'

export function modelUri(path: string): monaco.Uri {
  return monaco.Uri.from({ scheme: MODEL_SCHEME, path: `/${path}` })
}

export function pathFromUri(uri: monaco.Uri): string {
  return uri.path.startsWith('/') ? uri.path.slice(1) : uri.path
}
