import { createSignal, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { Editor as TiptapEditor, Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import type { Node as PMNode } from '@tiptap/pm/model';
import { HASHTAG_RE, getHashtagMode, looksLikeMarkdown, markdownToHtml } from '../lib/markdown';
import StarterKit from '@tiptap/starter-kit';
import { TaskList } from '@tiptap/extension-task-list';
import { TaskItem } from '@tiptap/extension-task-item';
import Highlight from '@tiptap/extension-highlight';
import Image from '@tiptap/extension-image';
import TextAlign from '@tiptap/extension-text-align';
import Typography from '@tiptap/extension-typography';
import { Placeholder } from '@tiptap/extension-placeholder';
import { TableKit } from '@tiptap/extension-table';
import {
  IconAlignCenter, IconAlignLeft, IconBold, IconCode, IconHighlight, IconHr, IconImage, IconItalic,
  IconLink, IconList, IconListOrdered, IconQuote, IconRedo, IconStrike, IconTable, IconTasks,
  IconUnderline, IconUndo,
} from './Icons';

export interface EditorProps {
  html: string;
  editable?: boolean;
  placeholder?: string;
  onChange: (html: string, text: string) => void;
  onReady?: (editor: TiptapEditor) => void;
  onBlur?: () => void;
  requestLink?: (current: string) => Promise<string | null>;
  onError?: (msg: string) => void;
  header?: JSX.Element;
  footer?: JSX.Element;
}

/** Older bodies (ENEX imports, templates) mark task items with data-checked only; Tiptap needs data-type="taskItem". */
function normalizeHtml(html: string): string {
  if (!html || !html.includes('taskList')) return html;
  return html.replace(/<li(?![^>]*data-type=)([^>]*\bdata-checked=)/g, '<li data-type="taskItem"$1');
}

/** Highlights #hashtags in the text (they become tags when the note is saved). */
function hashtagDecorations(doc: PMNode): DecorationSet {
  const decos: Decoration[] = [];
  const mode = getHashtagMode();
  if (mode === 'off') return DecorationSet.empty;
  const first = doc.firstChild;
  const firstEnd = first && first.type.name === 'paragraph' ? first.nodeSize : -1;
  doc.descendants((node, pos, parent) => {
    if (mode === 'firstLine' && pos >= firstEnd) return false;
    if (!node.isText || !node.text) return;
    if (parent?.type.name === 'codeBlock' || node.marks.some((m) => m.type.name === 'code' || m.type.name === 'link')) return;
    for (const m of node.text.matchAll(HASHTAG_RE)) {
      if (!/\p{L}/u.test(m[2])) continue;
      const from = pos + (m.index ?? 0) + m[1].length;
      decos.push(Decoration.inline(from, from + m[2].length + 1, { class: 'hashtag' }));
    }
  });
  return DecorationSet.create(doc, decos);
}
const Hashtags = Extension.create({
  name: 'hashtags',
  addProseMirrorPlugins() {
    const key = new PluginKey('hashtags');
    return [
      new Plugin({
        key,
        state: {
          init: (_c, state) => hashtagDecorations(state.doc),
          apply: (tr, old) => (tr.docChanged ? hashtagDecorations(tr.doc) : old),
        },
        props: { decorations: (state) => key.getState(state) },
      }),
    ];
  },
});

const MAX_IMAGE_BYTES = 4 * 1024 * 1024;

/** Plain text for search/snippets; task items get [ ]/[x] markers. */
function editorText(ed: TiptapEditor): string {
  const out: string[] = [];
  ed.state.doc.descendants((node) => {
    if (node.type.name === 'taskItem') {
      out.push(`${node.attrs.checked ? '[x]' : '[ ]'} ${node.textContent}`);
      return false;
    }
    if (node.isTextblock) {
      out.push(node.textContent);
      return false;
    }
    return true;
  });
  return out.join('\n').replace(/\n{3,}/g, '\n\n').trim();
}

export function RichEditor(props: EditorProps) {
  let host: HTMLDivElement | undefined;
  let fileInput: HTMLInputElement | undefined;
  const [editor, setEditor] = createSignal<TiptapEditor | null>(null);
  // bump on every transaction so toolbar active states re-evaluate
  const [tick, setTick] = createSignal(0);

  onMount(() => {
    const ed = new TiptapEditor({
      element: host!,
      editable: props.editable !== false,
      content: normalizeHtml(props.html || ''),
      extensions: [
        StarterKit.configure({
          heading: { levels: [1, 2, 3] },
          link: { openOnClick: false, autolink: true, HTMLAttributes: { rel: 'noopener noreferrer', target: '_blank' } },
        }),
        TaskList,
        TaskItem.configure({ nested: true }),
        Highlight,
        Image.configure({ allowBase64: true }),
        TextAlign.configure({ types: ['heading', 'paragraph'] }),
        Typography,
        Placeholder.configure({ placeholder: props.placeholder ?? 'Start writing…' }),
        TableKit.configure({ table: { resizable: false } }),
        Hashtags,
      ],
      editorProps: {
        attributes: { class: 'ProseMirror', spellcheck: 'true', 'aria-label': 'Note body', role: 'textbox', 'aria-multiline': 'true' },
        // Pasting Markdown from another app (plain text only) converts it to formatting.
        handlePaste: (_view, event) => {
          const data = event.clipboardData;
          if (!data) return false;
          const html = data.getData('text/html');
          const text = data.getData('text/plain');
          if (html || !text || !looksLikeMarkdown(text)) return false;
          if (editor()?.isActive('codeBlock')) return false;
          editor()?.chain().focus().insertContent(markdownToHtml(text)).run();
          return true;
        },
        handleDOMEvents: {
          click: (_view, ev) => {
            // Cmd/Ctrl+click opens links in the system browser
            const a = (ev.target as HTMLElement).closest('a');
            if (a && (ev.metaKey || ev.ctrlKey)) {
              window.open(a.getAttribute('href') ?? '', '_blank', 'noopener');
              return true;
            }
            return false;
          },
        },
      },
      onUpdate: ({ editor: e }) => props.onChange(e.getHTML(), editorText(e)),
      onTransaction: () => setTick((t) => t + 1),
      onBlur: () => props.onBlur?.(),
    });
    setEditor(ed);
    props.onReady?.(ed);
  });

  onCleanup(() => editor()?.destroy());

  const is = (name: string, attrs?: Record<string, unknown>) => {
    tick();
    return editor()?.isActive(name, attrs) ?? false;
  };
  const chain = () => editor()!.chain().focus();

  async function setLink() {
    const ed = editor();
    if (!ed) return;
    const prev = (ed.getAttributes('link').href as string) ?? '';
    const url = props.requestLink ? await props.requestLink(prev) : null;
    if (url === null) return;
    if (url === '') {
      chain().extendMarkRange('link').unsetLink().run();
      return;
    }
    const href = /^(https?:|mailto:)/i.test(url) ? url : `https://${url}`;
    if (ed.state.selection.empty && !ed.isActive('link')) {
      chain().insertContent({ type: 'text', text: url, marks: [{ type: 'link', attrs: { href } }] }).run();
    } else chain().extendMarkRange('link').setLink({ href }).run();
  }

  function pickImage(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    if (file.size > MAX_IMAGE_BYTES) {
      props.onError?.('Image is larger than 4 MB. Add it as an attachment instead.');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => chain().setImage({ src: reader.result as string, alt: file.name }).run();
    reader.readAsDataURL(file);
  }

  const Btn = (p: { label: string; active?: boolean; onClick: () => void; children: JSX.Element; disabled?: boolean }) => (
    <button
      type="button"
      class="icon-btn"
      classList={{ active: !!p.active }}
      title={p.label}
      aria-label={p.label}
      aria-pressed={p.active ? 'true' : 'false'}
      disabled={p.disabled}
      onMouseDown={(e) => e.preventDefault()}
      onClick={p.onClick}
    >
      {p.children}
    </button>
  );

  const blockValue = () => {
    tick();
    const ed = editor();
    if (!ed) return 'p';
    for (const l of [1, 2, 3]) if (ed.isActive('heading', { level: l })) return `h${l}`;
    if (ed.isActive('codeBlock')) return 'code';
    return 'p';
  };

  return (
    <div class="flex flex-col" style={{ flex: '1', 'min-height': '0' }}>
      <Show when={props.editable !== false}>
        <div class="editor-toolbar" role="toolbar" aria-label="Formatting">
          <Btn label="Undo" onClick={() => chain().undo().run()} disabled={(tick(), !editor()?.can().undo())}>
            <IconUndo />
          </Btn>
          <Btn label="Redo" onClick={() => chain().redo().run()} disabled={(tick(), !editor()?.can().redo())}>
            <IconRedo />
          </Btn>
          <span class="tb-sep" />
          <select
            class="select"
            aria-label="Text style"
            value={blockValue()}
            onChange={(e) => {
              const v = e.currentTarget.value;
              if (v === 'p') chain().setParagraph().run();
              else if (v === 'code') chain().setCodeBlock().run();
              else chain().setHeading({ level: Number(v.slice(1)) as 1 | 2 | 3 }).run();
            }}
          >
            <option value="p">Normal text</option>
            <option value="h1">Heading 1</option>
            <option value="h2">Heading 2</option>
            <option value="h3">Heading 3</option>
            <option value="code">Code block</option>
          </select>
          <span class="tb-sep" />
          <Btn label="Bold (Ctrl+B)" active={is('bold')} onClick={() => chain().toggleBold().run()}><IconBold /></Btn>
          <Btn label="Italic (Ctrl+I)" active={is('italic')} onClick={() => chain().toggleItalic().run()}><IconItalic /></Btn>
          <Btn label="Underline (Ctrl+U)" active={is('underline')} onClick={() => chain().toggleUnderline().run()}><IconUnderline /></Btn>
          <Btn label="Strikethrough" active={is('strike')} onClick={() => chain().toggleStrike().run()}><IconStrike /></Btn>
          <Btn label="Highlight" active={is('highlight')} onClick={() => chain().toggleHighlight().run()}><IconHighlight /></Btn>
          <Btn label="Inline code" active={is('code')} onClick={() => chain().toggleCode().run()}><IconCode /></Btn>
          <Btn label="Link" active={is('link')} onClick={setLink}><IconLink /></Btn>
          <span class="tb-sep" />
          <Btn label="Bulleted list" active={is('bulletList')} onClick={() => chain().toggleBulletList().run()}><IconList /></Btn>
          <Btn label="Numbered list" active={is('orderedList')} onClick={() => chain().toggleOrderedList().run()}><IconListOrdered /></Btn>
          <Btn label="Checklist" active={is('taskList')} onClick={() => chain().toggleTaskList().run()}><IconTasks /></Btn>
          <Btn label="Quote" active={is('blockquote')} onClick={() => chain().toggleBlockquote().run()}><IconQuote /></Btn>
          <span class="tb-sep" />
          <Btn label="Align left" active={false} onClick={() => chain().setTextAlign('left').run()}><IconAlignLeft /></Btn>
          <Btn label="Align center" active={(tick(), editor()?.isActive({ textAlign: 'center' }) ?? false)} onClick={() => chain().setTextAlign('center').run()}><IconAlignCenter /></Btn>
          <span class="tb-sep" />
          <Btn label="Insert table" active={is('table')} onClick={() => chain().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}><IconTable /></Btn>
          <Show when={is('table')}>
            <button type="button" class="btn btn-sm btn-ghost" onMouseDown={(e) => e.preventDefault()} onClick={() => chain().addRowAfter().run()}>+ Row</button>
            <button type="button" class="btn btn-sm btn-ghost" onMouseDown={(e) => e.preventDefault()} onClick={() => chain().addColumnAfter().run()}>+ Col</button>
            <button type="button" class="btn btn-sm btn-ghost" onMouseDown={(e) => e.preventDefault()} onClick={() => chain().deleteRow().run()}>- Row</button>
            <button type="button" class="btn btn-sm btn-ghost" onMouseDown={(e) => e.preventDefault()} onClick={() => chain().deleteColumn().run()}>- Col</button>
            <button type="button" class="btn btn-sm btn-ghost" onMouseDown={(e) => e.preventDefault()} onClick={() => chain().deleteTable().run()}>Delete table</button>
          </Show>
          <Btn label="Insert image" onClick={() => fileInput?.click()}><IconImage /></Btn>
          <Btn label="Divider" onClick={() => chain().setHorizontalRule().run()}><IconHr /></Btn>
          <input ref={fileInput} type="file" accept="image/*" style={{ display: 'none' }} onChange={pickImage} />
        </div>
      </Show>
      <div class="editor-scroll">
        <div class="editor-inner">
          {props.header}
          <div ref={host} class="editor-host" />
          {props.footer}
        </div>
      </div>
    </div>
  );
}
