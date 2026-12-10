import { ref } from 'vue';

/** A file or folder someone asked to attach to the next Scout message from outside the chat panel. */
export interface ScoutAttachRequest {
  path: string;
  isDir: boolean;
  name: string;
}

/** Drag type for rows dragged out of the file tree. */
export const TREE_DRAG_TYPE = 'application/x-scout-path';

/**
 * Waiting attach requests (from the file tree's menu, for example). The chat panel takes
 * them as soon as it is open, so a request made while it is closed is not lost.
 */
export const pendingScoutAttachments = ref<ScoutAttachRequest[]>([]);

export function attachToScout(...items: ScoutAttachRequest[]) {
  pendingScoutAttachments.value = [...pendingScoutAttachments.value, ...items];
}
