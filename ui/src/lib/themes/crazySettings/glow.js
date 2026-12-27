import { t } from '../../i18n/index.js';

/** The same group in every Crazy theme, read by crazyGlow.js. */
export const glowGroup = [
  t('Glow on hover'),
  [
    ['halo', t('Intensity of the glow'), 1, 0, 3, 0.1, '×'],
    ['haloSize', t('Size of the glow'), 28, 4, 120, 2, ' px'],
  ],
];
