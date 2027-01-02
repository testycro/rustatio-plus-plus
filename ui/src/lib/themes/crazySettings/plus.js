import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Background'),
      [
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['auroras', t('Auroras'), 1, 0, 2.5, 0.1, '×'],
        ['stars', t('Stars'), 90, 0, 400, 10, ''],
        ['comets', t('Comets'), 1, 0, 8, 0.2, '×'],
        ['grid', t('Perspective grid'), 1, 0, 3, 0.1, '×'],
      ],
    ],
    [
      t('3D'),
      [
        ['pluses', t('Flying "+" signs'), 80, 0, 300, 10, ''],
        ['speed', t('Flight speed'), 1, 0, 6, 0.1, '×'],
        ['depth', t('Visibility of the "+" signs'), 0.3, 0, 1, 0.05, 'ratio'],
        ['lean', t('Tilting panels'), 1.5, 0, 3, 0.1, '×'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Fireworks on click'), 1, 0, 4, 0.1, '×'],
        ['trail', t('Trail of the pointer'), 1, 0, 4, 0.1, '×'],
        ['traffic', t('"++" rising from uploads'), 1, 0, 4, 0.1, '×'],
      ],
    ],
  ],
  presets: [
    [
      t('Readable'),
      {
        panel: 90,
        framePanels: 0,
        auroras: 0.5,
        comets: 0.4,
        grid: 0.3,
        pluses: 30,
        lean: 0.3,
        click: 0.5,
        trail: 0,
      },
    ],
    [t('Hyperspace'), { stars: 300, comets: 5, pluses: 220, speed: 4, depth: 0.5, grid: 2 }],
    [
      t('Everything at once'),
      {
        panel: 45,
        auroras: 2.2,
        stars: 400,
        comets: 8,
        grid: 2.4,
        pluses: 300,
        speed: 2.4,
        depth: 0.7,
        lean: 2.4,
        click: 3,
        trail: 3,
        traffic: 3,
      },
    ],
  ],
  actions: [['fireworks', t('Fireworks')]],
};
