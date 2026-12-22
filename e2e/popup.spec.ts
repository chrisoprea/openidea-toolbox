import { expect, test } from '@playwright/test'

test.beforeEach(async ({ page }) => {
  // Pinned, so the suite checks the same UI whatever OS runs it.
  await page.goto('/?platform=windows')
  await expect(page.getByRole('heading', { name: 'Installed' })).toBeVisible()
})

test('tools tab lists installed and available products', async ({ page }) => {
  await expect(page.getByText('OpenIDEA Nightly')).toBeVisible()
  await expect(page.getByText('DotCraft')).toBeVisible()
})

test('update from tools tab after confirmation', async ({ page }) => {
  await page.getByRole('button', { name: 'Check for updates' }).click()
  await page.locator('[tabindex="0"]', { hasText: 'OpenIDEA' }).first().getByRole('button', { name: 'Update' }).click()
  await expect(page.getByText('its signature is verified')).toBeVisible()
  await page.getByRole('button', { name: 'Update', exact: true }).click()
  await expect(page.getByText('Update installed')).toBeVisible({ timeout: 10_000 })
})

test('a Toolbox update is offered in the popup', async ({ page }) => {
  const banner = page.getByRole('status').filter({ hasText: 'Toolbox 0.2.0 is available' })
  await expect(banner).toBeVisible()
  await expect(banner.getByRole('button', { name: 'Restart to update' })).toBeEnabled()
})

test('get installs an available tool with progress', async ({ page }) => {
  await page.getByRole('button', { name: 'Install', exact: true }).first().click()
  await expect(page.getByText('Installed', { exact: true }).last()).toBeVisible({ timeout: 10_000 })
  await expect(page.getByRole('button', { name: 'Install', exact: true })).toHaveCount(1, { timeout: 10_000 })
})

test('projects tab: search and open', async ({ page }) => {
  await page.getByRole('link', { name: 'Projects' }).click()
  // Changing tabs closes the search; open it once the tab is in place.
  await expect(page.getByRole('heading', { name: 'Pinned & favorites' })).toBeVisible()
  await page.getByRole('button', { name: 'Search' }).click()
  await page.getByRole('textbox', { name: 'Search' }).fill('edge')
  await expect(page.getByText('edge-proxy', { exact: true })).toBeVisible()
  await expect(page.getByText('billing-api', { exact: true })).toHaveCount(0)
  await page.getByText('edge-proxy', { exact: true }).click()
  await expect(page.getByText('Launched')).toBeVisible()
})

test('typing in a list starts the search', async ({ page }) => {
  await page.getByRole('link', { name: 'Projects' }).click()
  await expect(page.getByRole('heading', { name: 'Pinned & favorites' })).toBeVisible()
  await page.keyboard.type('edge')
  await expect(page.getByRole('textbox', { name: 'Search' })).toHaveValue('edge')
  await expect(page.getByText('edge-proxy', { exact: true })).toBeVisible()
  await expect(page.getByText('billing-api', { exact: true })).toHaveCount(0)
})

test('projects tab: scan finds projects', async ({ page }) => {
  await page.getByRole('link', { name: 'Projects' }).click()
  await page.getByRole('button', { name: 'Scan' }).click()
  await expect(page.getByText('Scan completed')).toBeVisible({ timeout: 10_000 })
  await expect(page.getByText('shop-frontend', { exact: true })).toBeVisible()
})

test('remove project keeps folder (confirmation)', async ({ page }) => {
  await page.getByRole('link', { name: 'Projects' }).click()
  const row = page.locator('[tabindex="0"]', { hasText: 'legacy-erp' })
  await row.hover()
  await row.getByRole('button', { name: 'Actions' }).click()
  await page.getByRole('menuitem', { name: 'Remove from Toolbox…' }).click()
  await expect(page.getByText('The project folder and its files are not touched.')).toBeVisible()
  await page.getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(page.getByText('legacy-erp', { exact: true })).toHaveCount(0)
})

test('settings persist and back navigation', async ({ page }) => {
  await page.getByRole('link', { name: 'Settings' }).click()
  await page.locator('input[type=number]').last().fill('30')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('Settings saved')).toBeVisible()
  await page.getByRole('button', { name: 'Back' }).first().click()
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.locator('input[type=number]').last()).toHaveValue('30')
})

test('the chosen icon replaces the one in the header', async ({ page }) => {
  const logo = page.locator('header img')
  const before = await logo.getAttribute('src')
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByRole('radio', { name: 'Cube', exact: true })).toBeChecked()
  await page.locator('label', { has: page.getByRole('radio', { name: 'Tool case' }) }).click()
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('Settings saved')).toBeVisible()
  await page.getByRole('button', { name: 'Back' }).first().click()
  await expect(logo).not.toHaveAttribute('src', before!)
})

test('settings selects open inside the popup', async ({ page }) => {
  await page.getByRole('link', { name: 'Settings' }).click()
  await page.getByRole('combobox', { name: 'Theme' }).click()
  await page.getByRole('option', { name: 'Dark' }).click()
  await expect(page.getByRole('combobox', { name: 'Theme' })).toHaveText(/Dark/)
  await expect(page.locator('html')).toHaveClass(/dark/)
  await page.getByRole('combobox', { name: 'Channel' }).click()
  await page.getByRole('option', { name: 'Nightly' }).click()
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByText('Settings saved')).toBeVisible()
})

test('screenshots @screens', async ({ page }) => {
  await page.waitForTimeout(400)
  await page.screenshot({ path: 'test-results/screens/tools.png' })
  await page.getByRole('link', { name: 'Projects' }).click()
  await page.waitForTimeout(300)
  await page.screenshot({ path: 'test-results/screens/projects.png' })
  await page.getByRole('link', { name: 'Settings' }).click()
  await page.waitForTimeout(300)
  await page.screenshot({ path: 'test-results/screens/settings.png' })
})

test('right-click opens the app menus instead of the browser one', async ({ page }) => {
  await page.locator('[tabindex="0"]', { hasText: 'OpenIDEA' }).first().click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: 'Show in Explorer' })).toBeVisible()
  await page.keyboard.press('Escape')

  await page.getByRole('link', { name: 'Projects' }).click()
  await page.locator('[data-project]').first().click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: 'Copy path' })).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Search' }).click()
  const search = page.getByRole('textbox', { name: 'Search' })
  await search.fill('edge')
  await search.selectText()
  await search.click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: 'Copy' })).toBeEnabled()
  await page.getByRole('menuitem', { name: 'Select All' }).click()
  await expect(page.getByRole('menuitem', { name: 'Copy' })).toBeHidden()
})

test('installed tools reorder with Ctrl+Shift+Arrow', async ({ page }) => {
  const names = () => page.locator('[data-installation] .text-title').allTextContents()
  const first = (await names())[0]
  await page.locator('[data-installation] .row').first().focus()
  await page.keyboard.press('Control+Shift+ArrowDown')
  await expect.poll(async () => (await names())[1]).toBe(first)
  await expect(page.locator('[data-installation] .row').nth(1)).toBeFocused()
})

test('WSL projects show their distro', async ({ page }) => {
  await page.getByRole('link', { name: 'Projects' }).click()
  await page.getByRole('button', { name: 'Search' }).click()
  await page.getByRole('textbox', { name: 'Search' }).fill('dotfiles')
  // Local is the default environment: the WSL project is not listed there.
  await expect(page.getByTestId('wsl-badge')).toHaveCount(0)
  await page.getByTestId('environment-switcher').click()
  await page.getByRole('menuitem', { name: /WSL · Ubuntu/ }).click()
  await expect(page.getByTestId('wsl-badge')).toHaveText('Ubuntu')
  const row = page.locator('[tabindex="0"]', { hasText: 'dotfiles' })
  await expect(row).toContainText('~/dotfiles')
  await expect(row).not.toContainText('wsl.localhost')
  // A long branch shortens itself; the project name stays whole.
  const name = row.locator('.text-title')
  await expect(name).toHaveText('dotfiles')
  expect(await name.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
  await expect(row.getByTestId('branch-badge')).toHaveAttribute('title', 'feature/add-user-settings-page')
  await page.keyboard.press('Alt+1')
  await expect(page.getByTestId('environment-switcher')).toContainText('Local')
})

test('macOS shows Finder and no Windows-only actions', async ({ page }) => {
  await page.goto('/?platform=macos')
  await page.locator('[tabindex="0"]', { hasText: 'OpenIDEA' }).first().click({ button: 'right' })
  await expect(page.getByRole('menuitem', { name: 'Show in Finder' })).toBeVisible()
  await expect(page.getByRole('menuitem', { name: 'Run as administrator' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await page.getByRole('link', { name: 'Projects' }).click()
  await page.getByTestId('environment-switcher').click()
  await expect(page.getByRole('menuitem', { name: /Local/ })).toBeVisible()
  await expect(page.getByRole('menuitem', { name: /WSL/ })).toHaveCount(0)
})
