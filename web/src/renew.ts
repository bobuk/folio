// Puts new nodes in the place of old ones and leaves alone every node that says the same: what a
// person selected in it, and where they read, live on.

const keyOf = (n: Node): string | undefined => (n instanceof HTMLElement ? n.dataset['key'] : undefined);

/** `old` can become `fresh` from the inside. */
const sameOne = (old: Node, fresh: Node): boolean =>
  old instanceof HTMLElement && fresh instanceof HTMLElement && old.tagName === fresh.tagName
  && keyOf(old) !== undefined && keyOf(old) === keyOf(fresh);

export function renew(root: HTMLElement, fresh: Node[]): void {
  let at: Node | null = root.firstChild;
  for (const node of fresh) {
    let old = at;
    while (old && !old.isEqualNode(node) && !sameOne(old, node)) old = old.nextSibling;
    if (!old) {
      root.insertBefore(node, at);
      continue;
    }
    while (at !== old) {
      const gone: Node = at!;
      at = gone.nextSibling;
      root.removeChild(gone);
    }
    at = old.nextSibling;
    if (old.isEqualNode(node)) continue;
    const [was, now] = [old as HTMLElement, node as HTMLElement];
    was.className = now.className;
    renew(was, [...now.childNodes]);
  }
  while (at) {
    const gone: Node = at;
    at = gone.nextSibling;
    root.removeChild(gone);
  }
}
