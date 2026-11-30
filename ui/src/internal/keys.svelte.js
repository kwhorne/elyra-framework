// The keys, shown (RFC 0085): a component's own keys for the ⌘/ sheet,
// registered while it's mounted, for the element it works in. The sheet
// shows the focused element's nearest, so a component's keys are listed
// while the focus is in it.

import { registerShortcuts } from "@elyra/runtime";

let next = 0;

/**
 * Register `items()` (`{ keys, label, when? }`) under `title()` for the
 * element `root()` returns, again when any of them changes.
 */
export function useKeys(root, title, items) {
  const id = `elyra-keys-${++next}`;
  $effect(() => {
    const element = root();
    const list = items();
    if (!element || list.length === 0) return;
    return registerShortcuts(id, list, { title: title(), element });
  });
}
