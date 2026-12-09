// One app-wide question dialog ("Save changes?"), asked with a promise.
//
//   const answer = await askUser({ title, message, buttons });
//
// `answer` is the id of the button pressed, or 'cancel' when the dialog was dismissed
// (Escape, clicking outside, or another question replacing it).

import { reactive } from 'vue';

export interface ConfirmButton {
  id: string;
  label: string;
  /** primary = the safe, expected choice (gets focus). danger = loses something. */
  kind?: 'primary' | 'danger' | 'plain';
}

export interface ConfirmRequest {
  title: string;
  message: string;
  buttons: ConfirmButton[];
}

export const confirmState = reactive<ConfirmRequest & { open: boolean }>({
  open: false,
  title: '',
  message: '',
  buttons: [],
});

let resolver: ((id: string) => void) | null = null;

export function askUser(request: ConfirmRequest): Promise<string> {
  resolver?.('cancel');
  confirmState.title = request.title;
  confirmState.message = request.message;
  confirmState.buttons = request.buttons;
  confirmState.open = true;
  return new Promise((resolve) => {
    resolver = resolve;
  });
}

export function answerConfirm(id: string) {
  const resolve = resolver;
  resolver = null;
  confirmState.open = false;
  resolve?.(id);
}
