import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Hue of the ice'), 202, 0, 360, 1, '°'],
        ['hue2', t('Hue of the northern lights'), 154, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.6, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Glacier'),
      [
        ['cracks', t('Cracks in the ice'), 0.6, 0, 1, 0.05, 'ratio'],
        ['aurora', t('Northern lights'), 1, 0, 3, 0.1, '×'],
        ['snow', t('Snowflakes'), 260, 0, 600, 10, ''],
        ['heap', t('Depth of the snow'), 24, 0, 140, 2, ' px'],
        ['frost', t('Frost on the window'), 0.3, 0, 1.5, 0.05, 'ratio'],
        ['melt', t('Warmth of the pointer'), 130, 0, 400, 10, ' px'],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Cracks in the button'), 0.6, 0, 2, 0.1, 'ratio'],
        ['grow', t('Growth on hover'), 0.07, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Broken ice on click'), 1, 0, 4, 0.1, '×'],
        ['icicles', t('Icicles under the hovered row'), 1, 0, 4, 0.1, '×'],
        ['penguin', t('Penguin'), 1, 0, 4, 0.1, '×'],
        ['traffic', t('Uploads turned into snowflakes'), 1, 0, 5, 0.1, '×'],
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
        snow: 20,
        heap: 10,
        frost: 0.2,
        click: 0.4,
        icicles: 0.4,
        traffic: 0.4,
        lean: 0,
        light: 0.4,
        cracks: 0.4,
      },
    ],
    [t('Polar night'), { hue: 224, hue2: 144, light: 0.15, aurora: 2.6, snow: 80 }],
    [
      t('Blizzard'),
      { hue: 206, hue2: 200, light: 1, aurora: 0.2, snow: 560, heap: 80, frost: 1.1 },
    ],
    [t('Strawberry sorbet'), { hue: 336, hue2: 28, light: 0.9, aurora: 1.4, heap: 40 }],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1,
        cracks: 1,
        aurora: 2.6,
        snow: 520,
        heap: 100,
        frost: 1.2,
        melt: 240,
        fill: 1.6,
        grow: 0.16,
        click: 3,
        icicles: 2.6,
        penguin: 2.4,
        traffic: 4,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['hail', t('Hail')],
    ['freeze', t('Ice age')],
    ['penguin', t('Make the penguin jump')],
  ],
};
