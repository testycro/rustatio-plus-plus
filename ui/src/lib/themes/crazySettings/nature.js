import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

// The same glow as in the other themes, only softer
const [glowTitle, glowRows] = glowGroup;
const softGlow = [
  glowTitle,
  glowRows.map(([key, label, value, ...rest]) => [
    key,
    label,
    key === 'halo' ? 0.6 : value,
    ...rest,
  ]),
];

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Hue of the forest'), 156, 0, 360, 1, '°'],
        ['hue2', t('Hue of the fairy lights'), 50, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.62, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Clearing'),
      [
        ['breeze', t('Strength of the breeze'), 1, 0, 4, 0.1, '×'],
        ['season', t('Season, from summer to autumn'), 0, 0, 1, 0.01, 'ratio'],
        ['seasonSpeed', t('Speed of the season change'), 1, 0.1, 10, 0.1, '×'],
        ['night', t('Nightfall'), 0, 0, 1, 0.01, 'ratio'],
        ['falls', t('Waterfalls'), 1, 0, 2, 0.1, '×'],
        ['moon', t('Size of the moon'), 1, 0, 2.5, 0.1, '×'],
        ['rays', t('Rays of light'), 0.6, 0, 1, 0.05, 'ratio'],
        ['mist', t('Mist'), 0.555, 0, 1.5, 0.015, 'share'],
        ['fireflies', t('Fireflies'), 26, 0, 120, 2, ''],
        ['petals', t('Falling leaves'), 14, 0, 80, 1, ''],
      ],
    ],
    [
      t('Meadow'),
      [
        ['meadow', t('Height of the grass'), 40, 0, 140, 2, ' px'],
        ['flowers', t('Flowers and mushrooms'), 1, 0, 3, 0.1, '×'],
        ['hedgehog', t('Sleeping hedgehog'), 1, 0, 2.5, 0.1, '×'],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Flowers growing in the button'), 1, 0, 4, 0.1, '×'],
        ['breath', t('Breathing buttons'), 1, 0, 4, 0.1, '×'],
        ['grow', t('Growth on hover'), 0.05, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    softGlow,
    [
      t('Magic'),
      [
        ['click', t('Flower blooming on click'), 1, 0, 3, 0.1, '×'],
        ['fairy', t('Fairy around the pointer'), 1, 0, 3, 0.1, '×'],
        ['row', t('Ivy on the hovered row'), 1, 0, 3, 0.1, '×'],
        ['traffic', t('Uploads turned into butterflies'), 1, 0, 6, 0.1, '×'],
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
        light: 0.42,
        fireflies: 10,
        petals: 2,
        meadow: 22,
        breath: 0.4,
        click: 0.6,
        fairy: 0,
        row: 0.5,
        traffic: 0.5,
        lean: 0,
      },
    ],
    [t('Cherry blossoms'), { hue: 322, hue2: 340, petals: 44, mist: 0.4 }],
    [t('Bluebell wood'), { hue: 250, hue2: 186, night: 0.45, flowers: 2, mist: 0.75 }],
    [t('Autumn'), { season: 1, petals: 30, breeze: 1.4 }],
    [t('Moonlit night'), { night: 1, light: 0.85, fireflies: 70, mist: 0.75 }],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 0.9,
        breeze: 2,
        falls: 1.8,
        moon: 1.8,
        rays: 1,
        mist: 0.7,
        fireflies: 110,
        petals: 60,
        meadow: 90,
        flowers: 2.6,
        hedgehog: 1.8,
        fill: 3,
        breath: 2.5,
        grow: 0.12,
        click: 2.4,
        fairy: 1.8,
        row: 2.2,
        traffic: 5,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['turn', t('Change the season')],
    ['breath', t('Gust of leaves')],
    ['wake', t('Wake the hedgehog')],
    ['bloom', t('Let the forest grow')],
  ],
};
