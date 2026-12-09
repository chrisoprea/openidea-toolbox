import MarkdownIt from 'markdown-it'

// Raw HTML disabled: release notes come from remote sources and must not inject markup.
const md = new MarkdownIt({ html: false, linkify: true, breaks: false })

export function renderMarkdown(source: string | null | undefined): string {
  return source ? md.render(source) : ''
}
