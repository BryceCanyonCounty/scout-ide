import { invoke } from '@tauri-apps/api/core';
import type { FileEdit } from '@/composables/useBackend';
import type { ReviewGuard } from './review';

export function verifyLuaEdit(root: string, edit: FileEdit) {
  return invoke<{
    passed: boolean;
    syntax_error?: string;
    sim_error?: string;
    errors: number;
    warnings: number;
    unverified_hashes: number;
    not_natives: number;
    natives_note?: string;
    diagnostics: { message: string }[];
  }>('verify_proposal', { root, path: edit.path, content: edit.content });
}

export async function checkAutomaticEdits(root: string, edits: FileEdit[], guard: ReviewGuard) {
  for (const edit of edits) {
    if (!/\.lua$/i.test(edit.path)) continue;
    const report = await verifyLuaEdit(root, edit);
    if (!report?.passed) {
      const reason = report?.syntax_error || report?.sim_error || report?.diagnostics?.[0]?.message;
      throw new Error('Auto stopped before saving ' + edit.path + '. ' + (reason || 'Lua checks failed.'));
    }
  }
  if (guard.recheck) {
    const result = await guard.recheck(edits);
    if (!result.passed || (result.stillCurrent && !await result.stillCurrent()))
      throw new Error('Auto stopped before saving. ' + result.label + ' · ' + result.detail);
  }
}
