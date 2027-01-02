import { t } from '../../i18n/index.js';

/** The same group in every Crazy theme, read by crazyFrames.js. */
export const framesGroup = [
  t('Window decoration'),
  [
    ['frameAmount', t('Amount of decoration'), 1, 0.3, 2, 0.1, '×'],
    ['frameSize', t('Size of the decoration'), 1, 0.5, 2, 0.1, '×'],
    ['frameSpeed', t('Speed of the decoration'), 1, 0.2, 3, 0.1, '×'],
    ['frameAlpha', t('Opacity around everything'), 1, 0, 1, 0.05, 'ratio'],
    ['framePanels', t('Opacity around the panels of the page'), 1, 0, 1, 0.05, 'ratio'],
  ],
];
