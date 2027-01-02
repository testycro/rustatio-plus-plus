import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Main hue'), 212, 0, 360, 1, '°'],
        ['hue2', t('Second hue'), 172, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.7, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Sky'),
      [
        ['speed', t('Strength of the wind'), 3.6, 0, 6, 0.1, '×'],
        ['clouds', t('Clouds'), 0.6, 0, 1, 0.05, 'ratio'],
        ['lines', t('Lines of the gusts'), 7, 0, 40, 1, ''],
        ['leaves', t('Leaves and seeds'), 18, 0, 140, 2, ''],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Speed of the pinwheel'), 1, 0, 5, 0.1, '×'],
        ['sway', t('Swaying buttons'), 1, 0, 5, 0.1, '×'],
        ['grow', t('Growth on hover'), 0.08, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Whirlwind on click'), 1, 0, 3, 0.1, '×'],
        ['kite', t('Kite tied to the pointer'), 1, 0, 3, 0.1, '×'],
        ['row', t('Draught in the hovered row'), 1, 0, 4, 0.1, '×'],
        ['traffic', t('Uploads leaving on paper planes'), 1, 0, 6, 0.1, '×'],
        ['lean', t('Tilting panels'), 1.5, 0, 4, 0.1, '×'],
      ],
    ],
  ],
  presets: [
    [
      t('Readable'),
      {
        panel: 90,
        framePanels: 0,
        speed: 0.5,
        lines: 2,
        leaves: 4,
        sway: 0.3,
        click: 0.5,
        kite: 0,
        row: 0.4,
        traffic: 0.5,
        lean: 0,
        light: 0.5,
      },
    ],
    [t('Sunset'), { hue: 330, hue2: 28, light: 0.9, speed: 1.6 }],
    [t('Autumn'), { hue: 24, hue2: 44, light: 0.6, leaves: 90, speed: 1.4 }],
    [
      t('Hurricane'),
      {
        hue: 206,
        hue2: 206,
        light: 0.35,
        clouds: 1,
        speed: 4.4,
        lines: 26,
        leaves: 70,
        sway: 4,
        lean: 2,
        click: 2,
      },
    ],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1.1,
        speed: 3.4,
        clouds: 0.8,
        lines: 34,
        leaves: 130,
        fill: 4,
        sway: 4,
        grow: 0.16,
        click: 2.6,
        kite: 2.6,
        row: 3,
        traffic: 5,
        lean: 2.6,
      },
    ],
  ],
  actions: [
    ['gust', t('Gust of wind')],
    ['twister', t('Whirlwinds')],
    ['storm', t('Blow everything away')],
  ],
};
