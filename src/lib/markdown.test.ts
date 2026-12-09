import { describe, expect, it } from 'vitest'
import { renderMarkdown } from './markdown'

describe('renderMarkdown', () => {
  it('renders markdown', () => expect(renderMarkdown('## Hi\n\n- a')).toContain('<h2>Hi</h2>'))
  it('escapes raw HTML from remote release notes', () => {
    const html = renderMarkdown('<img src=x onerror="alert(1)"> <script>alert(1)</script>')
    expect(html).not.toContain('<img')
    expect(html).not.toContain('<script')
  })
})
