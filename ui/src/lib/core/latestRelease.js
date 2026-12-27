// Latest published release of Rustatio++, read from the GitHub API (which allows requests from
// any page).
import { parseVersion } from './versions.js';

export const LATEST_RELEASE_API =
  'https://api.github.com/repos/testycro/rustatio-plus-plus/releases/latest';
export const RELEASES_PAGE = 'https://github.com/testycro/rustatio-plus-plus/releases';

/**
 * @param {typeof fetch} fetcher
 * @returns {Promise<{version: string, url: string}>}
 */
export async function fetchLatestRelease(fetcher = fetch) {
  const response = await fetcher(LATEST_RELEASE_API, {
    headers: { Accept: 'application/vnd.github+json' },
  });
  if (!response.ok) throw new Error(`GitHub answered HTTP ${response.status}`);
  const data = await response.json();
  const tag = typeof data?.tag_name === 'string' ? data.tag_name : '';
  if (!parseVersion(tag)) throw new Error(`Unexpected release tag: ${tag || 'none'}`);
  const url =
    typeof data.html_url === 'string' && data.html_url.startsWith(`${RELEASES_PAGE}/`)
      ? data.html_url
      : `${RELEASES_PAGE}/tag/${encodeURIComponent(tag)}`;
  return { version: tag.replace(/^v/, ''), url };
}
