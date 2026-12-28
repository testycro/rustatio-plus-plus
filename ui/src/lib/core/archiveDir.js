import { get, writable } from 'svelte/store';
import { getRunMode } from '$lib/api.js';
import {
  archiveSettings,
  isArchiveIncomplete,
  isDeleteIncomplete,
  resolveArchiveDir,
  resolveDeleteFiles,
} from './archiveSettings.js';

// Browser-only (WASM) mode has no torrent files on disk, so there is nothing to archive.
export function archiveSupported() {
  return getRunMode() !== 'wasm';
}

// Archive folder to send to the backend for the next deletion, or null.
export function currentArchiveDir() {
  return resolveArchiveDir(get(archiveSettings), archiveSupported());
}

// True when the archive checkbox is checked but no folder is filled in.
export function archiveIncomplete(settings) {
  return isArchiveIncomplete(settings, archiveSupported());
}

// "Also delete the .torrent file" of a grid deletion. Not kept between deletions: deleting
// files must be chosen each time.
export const deleteWatchFiles = writable(false);

// Whether the next grid deletion also deletes the torrent files of watch folder instances. An
// archive folder takes precedence.
export function currentDeleteFiles() {
  return resolveDeleteFiles(get(archiveSettings), get(deleteWatchFiles), archiveSupported());
}

// The confirm button waits for an archive folder only when the files are to be archived.
export function deleteOptionsIncomplete(settings, deleteFiles) {
  return isDeleteIncomplete(settings, deleteFiles, archiveSupported());
}
