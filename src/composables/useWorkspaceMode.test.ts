// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';
import { ref } from 'vue';
import { useWorkspaceMode } from './useWorkspaceMode';

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

it('remembers all three choices separately across switches and restart', () => {
  const folder = ref<string | null>('C:/servers/first');
  const { mode, selectMode } = useWorkspaceMode(() => folder.value);
  expect(mode.value).toBe('build');
  selectMode('auto');
  folder.value = 'D:/servers/first';
  expect(mode.value).toBe('build');
  selectMode('plan');
  folder.value = null;
  expect(mode.value).toBe('build');
  folder.value = 'c:\\Servers\\First\\';
  expect(mode.value).toBe('auto');
  expect(useWorkspaceMode(() => 'C:/servers/first').mode.value).toBe('auto');
  selectMode('build');
  expect(useWorkspaceMode(() => 'C:/servers/first').mode.value).toBe('build');
  folder.value = 'd:/servers/first/';
  expect(mode.value).toBe('plan');
});

it('does not persist a folderless choice or import a global Auto setting', () => {
  localStorage.setItem('scout-ide:agent-cfg:v1', JSON.stringify({ executionMode: 'auto' }));
  const folder = ref<string | null>(null);
  const { mode, selectMode } = useWorkspaceMode(() => folder.value);
  selectMode('auto');
  folder.value = 'C:/example';
  expect(mode.value).toBe('build');
  folder.value = null;
  expect(mode.value).toBe('build');
  expect(localStorage.length).toBe(1);
});

it('reports unavailable storage without blocking session changes', () => {
  vi.spyOn(localStorage, 'setItem').mockImplementation(() => { throw new Error('Quota'); });
  const { mode, selectMode, storageError } = useWorkspaceMode(() => 'C:/example');
  selectMode('auto');
  expect(mode.value).toBe('auto');
  expect(storageError.value).toBe(true);
});
