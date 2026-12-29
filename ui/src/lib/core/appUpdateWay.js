// How the desktop app installs an update, from the bundle it was installed from (as the updater
// of the app sees it: the bundler writes it into each package).

/**
 * - `updater`: the updater installs it (Windows, macOS, AppImage);
 * - `package`: the app installs its new .deb or .rpm package, with the password of an
 *   administrator;
 * - `manual`: the package is downloaded for the package manager (a Linux build made outside
 *   the bundler);
 * - `portable`: the new ZIP is extracted by hand.
 */
export function updateWayOf({ portable = false, platform, bundle }) {
  if (portable) return 'portable';
  if (platform === 'windows' || platform === 'macos') return 'updater';
  if (bundle === 'appimage') return 'updater';
  if (bundle === 'deb' || bundle === 'rpm') return 'package';
  return 'manual';
}

/** The kind of package to offer: the one installed, else the one of the distribution. */
export function packageTypeOf(bundle, distribution) {
  if (bundle === 'deb' || bundle === 'rpm') return bundle;
  return distribution === 'rpm' ? 'rpm' : 'deb';
}

/** The page of the package of a release, for a manual download. */
export function packageUrl(type, version, arch) {
  const base = `https://github.com/testycro/rustatio-plus-plus/releases/download/v${version}`;
  if (type === 'rpm') return `${base}/Rustatio-${version}-1.${arch}.rpm`;
  const debArch = arch === 'x86_64' ? 'amd64' : arch === 'aarch64' ? 'arm64' : arch;
  return `${base}/Rustatio_${version}_${debArch}.deb`;
}

const FAILURES = ['cancelled', 'no_admin_prompt', 'not_authorized', 'package_manager'];

/**
 * Why the install of a package failed: `{ code, detail }`, from what the app answered. `code` is
 * `other` for any other error (`detail` then holds it).
 */
export function installFailure(error) {
  if (FAILURES.includes(error?.code)) return { code: error.code, detail: error.detail ?? '' };
  return { code: 'other', detail: String(error?.code ?? error) };
}
