import { expect, test } from '@playwright/test';

test('editor history survives tab changes and reverting in the diff', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button',{name:'Practice with Lua'}).click();
  const editor = page.locator('.cm-content').first();
  await expect(editor).toBeVisible();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  await page.keyboard.type('local keep = true ');
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByRole('tab', { name: /welcome.lua/ }).click();
  await editor.focus();
  await page.keyboard.press('Control+z');
  await expect(editor).not.toContainText('local keep');
  await page.keyboard.press('Control+y');
  await expect(editor).toContainText('local keep');
  await page.getByRole('button', { name: 'Changes', exact: true }).click();
  await page.getByRole('button', { name: 'Revert Changes' }).click();
  await expect(editor).not.toContainText('local keep');
  await editor.focus();
  await page.keyboard.press('Control+z');
  await expect(editor).toContainText('local keep');
});

for (const theme of ['dark', 'light']) {
  test(`Lua syntax distinguishes roles in the ${theme} editor`, async ({ page }) => {
    await page.addInitScript(theme => {
      localStorage.setItem('scout-ide:prefs:v1', JSON.stringify({ theme }));
    }, theme);
    await page.goto('/');
    await page.getByRole('button', { name: 'Practice with Lua' }).click();
    const editor = page.locator('.cm-content').first();
    await editor.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.insertText([
      'local function Execute(owner, fn)',
      '  local lock = Acquire(owner)',
      "  if not lock then return Access.Err('timeout', 42) end",
      '  return fn(lock.token)',
      'end',
      '-- Waiting for work',
      'Wait(0)',
    ].join('\n'));
    await expect(editor.getByText('Acquire', { exact: true })).toBeVisible();
    const colors = await editor.locator('span').evaluateAll(spans =>
      Object.fromEntries(spans.map(span => [span.textContent, getComputedStyle(span).color]))
    );
    const roles = ['local', 'Execute', 'owner', 'lock', 'if', 'Access', "'timeout'", '42', 'token', '-- Waiting for work'];
    for (const role of roles) expect(colors[role], role).toBeTruthy();
    expect(new Set(roles.map(role => colors[role])).size).toBe(roles.length);
    expect(colors.Wait).toBe(colors.Execute);
    expect(colors.Err).toBe(colors.Execute);
  });
}
