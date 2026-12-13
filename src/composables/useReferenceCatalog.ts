import { shallowRef } from 'vue'
import { backend, friendlyError, type RedLookupStats } from './useBackend'

// Shared by the palette and Settings. Closing either panel cannot abort a
// refresh or lose the last verified index.
export const referenceBusy = shallowRef<'' | 'download' | 'folder'>('')
export const referenceError = shallowRef('')
export const referenceStats = shallowRef<RedLookupStats | null>(null)

export async function refreshReferenceCatalog(folder = '') {
  if (referenceBusy.value) return
  referenceBusy.value = folder ? 'folder' : 'download'
  referenceError.value = ''
  try {
    const next = await backend.syncRedLookupData(folder)
    if (!next?.total) throw Error('The reference index is empty.')
    referenceStats.value = next
    return next
  } catch (err) {
    referenceError.value = friendlyError(err)
  } finally {
    referenceBusy.value = ''
  }
}
