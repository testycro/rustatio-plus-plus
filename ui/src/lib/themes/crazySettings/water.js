import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Main hue'), 208, 0, 360, 1, '°'],
        ['hue2', t('Second hue'), 182, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.6, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Sea'),
      [
        ['rays', t('Sun rays'), 1, 0, 3, 0.1, '×'],
        ['caustics', t('Reflections in the water'), 1, 0, 3, 0.1, '×'],
        ['level', t('Water level'), 34, 0, 400, 2, ' px'],
        ['swell', t('Swell'), 1, 0, 6, 0.1, '×'],
        ['fish', t('Fish'), 6, 0, 40, 1, ''],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Filling of the button'), 0.7, 0, 1, 0.05, 'ratio'],
        ['grow', t('Growth on hover'), 0.08, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Splash on click'), 1, 0, 4, 0.1, '×'],
        ['bubbles', t('Bubbles'), 1, 0, 3, 0.1, '×'],
        ['wake', t('Wake of the pointer'), 1, 0, 4, 0.1, '×'],
        ['duck', t('Rubber duck'), 1, 0, 4, 0.1, '×'],
        ['row', t('Wave in the hovered row'), 1, 0, 3, 0.1, '×'],
        ['traffic', t('Uploads turned into bubbles'), 1, 0, 4, 0.1, '×'],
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
        level: 12,
        swell: 0.4,
        fish: 0,
        click: 0.4,
        bubbles: 0.4,
        wake: 0,
        row: 0.5,
        traffic: 0.4,
        lean: 0,
        light: 0.4,
      },
    ],
    [t('Lagoon'), { hue: 192, hue2: 164, light: 1.2, rays: 2, caustics: 2, fish: 14 }],
    [
      t('Abyss'),
      {
        hue: 232,
        hue2: 172,
        light: 0.1,
        rays: 0.2,
        caustics: 0.4,
        fish: 18,
        bubbles: 1.6,
      },
    ],
    [
      t('Swamp'),
      {
        hue: 96,
        hue2: 72,
        light: 0.4,
        rays: 0.6,
        caustics: 0.5,
        swell: 0.3,
        level: 60,
        bubbles: 2,
      },
    ],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1,
        rays: 2.4,
        caustics: 2.4,
        level: 190,
        swell: 5,
        fish: 32,
        fill: 0.9,
        grow: 0.16,
        click: 3,
        bubbles: 3,
        wake: 4,
        duck: 2.6,
        row: 2.4,
        traffic: 3,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['storm', t('Heavy rain')],
    ['tsunami', t('Tsunami')],
    ['duck', t('Make the duck jump')],
  ],
};
