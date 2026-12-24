// Markdown as elements. Nothing of a document is ever HTML: its marks are words, an image is its
// description, and only links to the web can be pressed. Each text remembers its source.
import { fromMarkdown } from 'mdast-util-from-markdown';
import { gfmFromMarkdown } from 'mdast-util-gfm';
import { gfm } from 'micromark-extension-gfm';
import type { Nodes, Parents, Root } from 'mdast';
import { align, alignCode, alignInline, type Map16 } from './source.ts';

/** The source of each text on the page. */
export const sources = new WeakMap<Text, Map16>();

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K, className = '', ...inside: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (className) e.className = className;
  e.append(...inside);
  return e;
}

/** Words shown as they are, all of them the source. */
export function plain(text: string): Text {
  const t = document.createTextNode(text);
  sources.set(t, align(text, 0, text.length, text, true) ?? { start: [], end: [] });
  return t;
}

/** Only these go to the browser when they are pressed: never a file, a script or a program. */
export function webAddress(url: string): string | null {
  try {
    const u = new URL(url);
    return ['http:', 'https:', 'mailto:'].includes(u.protocol) ? u.href : null;
  } catch {
    return null;
  }
}

class Drawing {
  private readonly src: string;
  private readonly links = new Map<string, string>();

  constructor(src: string, root: Root) {
    this.src = src;
    this.note(root);
  }

  private note(node: Nodes): void {
    if (node.type === 'definition') this.links.set(node.identifier, node.url);
    if ('children' in node) node.children.forEach((c) => this.note(c));
  }

  private text(value: string, node: Nodes, how: typeof align = align): Text {
    const t = document.createTextNode(value);
    const [from, to] = [node.position?.start.offset, node.position?.end.offset];
    const map = from === undefined || to === undefined ? null : how(this.src, from, to, value);
    if (map) sources.set(t, map);
    return t;
  }

  private inside(node: Parents): Node[] {
    return node.children.flatMap((c) => this.draw(c));
  }

  private link(url: string | undefined, node: Parents): Node[] {
    const to = url === undefined ? null : webAddress(url);
    if (!to) return [el('span', 'nolink', ...this.inside(node))];
    const a = el('a', '', ...this.inside(node));
    a.href = to;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    return [a];
  }

  draw(node: Nodes): Node[] {
    switch (node.type) {
      case 'text':
        return [this.text(node.value, node)];
      case 'paragraph':
        return [el('p', '', ...this.inside(node))];
      case 'heading':
        return [el(`h${Math.min(6, node.depth + 2)}` as 'h3', '', ...this.inside(node))];
      case 'emphasis':
        return [el('em', '', ...this.inside(node))];
      case 'strong':
        return [el('strong', '', ...this.inside(node))];
      case 'delete':
        return [el('del', '', ...this.inside(node))];
      case 'inlineCode':
        return [el('code', '', this.text(node.value, node, alignInline))];
      case 'code':
        return [el('pre', '', el('code', '', this.text(node.value, node, alignCode)))];
      case 'break':
        return [el('br')];
      case 'thematicBreak':
        return [el('hr')];
      case 'blockquote':
        return [el('blockquote', '', ...this.inside(node))];
      case 'list': {
        const list = el(node.ordered ? 'ol' : 'ul', '', ...this.inside(node));
        if (node.ordered && node.start) (list as HTMLOListElement).start = node.start;
        return [list];
      }
      case 'listItem': {
        const words = node.children.flatMap((c) => (c.type === 'paragraph' && !node.spread ? this.inside(c) : this.draw(c)));
        if (typeof node.checked !== 'boolean') return [el('li', '', ...words)];
        const box = el('span', 'box');
        box.dataset['mark'] = node.checked ? '☑' : '☐';
        box.setAttribute('role', 'img');
        box.setAttribute('aria-label', node.checked ? '☑' : '☐');
        return [el('li', 'task', box, ...words)];
      }
      case 'table': {
        const rows = node.children.map((row, r) => el('tr', '', ...row.children.map((c) => el(r ? 'td' : 'th', '', ...this.inside(c)))));
        return [el('div', 'wide', el('table', '', ...rows))];
      }
      case 'link':
        return this.link(node.url, node);
      case 'linkReference':
        return this.link(this.links.get(node.identifier), node);
      case 'image':
      case 'imageReference':
        // Never loaded: neither from the web nor from the person's computer.
        return [el('span', 'image', node.alt || ('url' in node ? node.url : ''))];
      case 'html':
        return [this.text(node.value, node, (s, a, b, v) => align(s, a, b, v, true))];
      case 'definition':
      case 'yaml':
        return [];
      case 'footnoteReference':
        return [el('sup', '', node.label ?? node.identifier)];
      case 'footnoteDefinition':
        return [el('div', 'footnote', el('sup', '', node.label ?? node.identifier), ...this.inside(node))];
      default:
        return 'children' in node ? this.inside(node as Parents) : [];
    }
  }
}

/** `src` as elements. */
export function markdown(src: string): Node[] {
  const root = fromMarkdown(src, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });
  const drawing = new Drawing(src, root);
  return root.children.flatMap((c) => drawing.draw(c));
}
