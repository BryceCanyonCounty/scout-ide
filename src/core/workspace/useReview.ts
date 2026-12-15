import { provide, shallowRef, type Ref } from 'vue';
import { backend, friendlyError, type CheckpointSummary, type FileEdit } from '@/composables/useBackend';
import { reviewKey, type Review, type ReviewGuard } from './review';
import { keyOf } from '@/core/editor/documents';
import { checkAutomaticEdits } from './verifyEdits';

interface Proposal {
  guard?:ReviewGuard;
  source: string;
  root: string;
  edits: FileEdit[];
}

interface Pending extends Proposal {
  done: (result: CheckpointSummary[]) => void;
}

export function useReview(
  root: Ref<string | null>,
  tabs: Ref<{ path: string; name: string; content: string; savedContent: string }[]>,
  reload: (paths: string[]) => Promise<void>,
  warn: (text: string) => void
) {
  const pendingReview = shallowRef<Pending | null>(null);
  let automatic: Proposal | null = null;
  const review: Review = async (edits, folder, source, guard) => {
    if (automatic || pendingReview.value || folder !== root.value)
      throw new Error('Review needs the original workspace.');
    if (source === 'Scout' && guard?.automatic) {
      automatic = { source, edits, root: folder, guard };
      try {
        await checkAutomaticEdits(folder, edits, guard);
        return await commit(automatic, edits);
      } finally {
        automatic = null;
      }
    }
    return new Promise((done) => {
      pendingReview.value = { source, edits, root: folder, done, guard };
    });
  };
  provide(reviewKey, review);
  function finishReview(result: CheckpointSummary[]) {
    pendingReview.value?.done(result);
    pendingReview.value = null;
  }
  function commitReview(edits: FileEdit[]) {
    return commit(pendingReview.value, edits);
  }
  async function commit(pending: Proposal | null, edits: FileEdit[]) {
    if (!pending || pending.root !== root.value) throw new Error('Workspace changed. Discard this proposal.');
    if (pending.guard) {
      const { proof, verify } = pending.guard;
      if (proof && (!proof.verified || edits.length !== pending.edits.length ||
          edits.some(e => !pending.edits.some(p => p.path === e.path && p.content === e.content && p.expected === e.expected))))
        throw new Error('The checked proposal must be applied together.');
      if (!await verify() || pending !== (pendingReview.value ?? automatic) || pending.root !== root.value)
        throw new Error('The script changed. Discard this proposal and repeat the checks.');
    }
    const paths = new Set(edits.map((e) => keyOf(e.path)));
    const dirty = tabs.value.find((t) => t.content !== t.savedContent && paths.has(keyOf(t.path)));
    if (dirty)
      throw new Error(
        `${dirty.name} has unsaved changes. Save or discard them before applying this proposal.`
      );
    const result = await backend.commitFiles(
      edits,
      false,
      pending.root,
      pending.source === 'Scout' ? 'scout' : pending.source.startsWith('Plugin · ') ? 'plugin' : 'rename'
    );
    try {
      await reload(edits.map((e) => e.path));
    } catch (e) {
      warn('Saved changes. Refresh failed. ' + friendlyError(e));
    }
    return result;
  }
  return { pendingReview, commitReview, finishReview, review };
}
