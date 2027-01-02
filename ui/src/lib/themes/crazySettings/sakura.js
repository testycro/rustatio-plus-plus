import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Hue of the blossoms'), 330, 0, 360, 1, '°'],
        ['hue2', t('Hue of the sun'), 26, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.8, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Mount Fuji'),
      [
        ['hour', t('Time of the day'), 0, 0, 1, 0.01, 'ratio'],
        ['clouds', t('Clouds'), 0.5, 0, 1, 0.05, 'ratio'],
        ['mist', t('Mist'), 0.6, 0, 1, 0.05, 'ratio'],
        ['lanterns', t('Light of the lanterns'), 1, 0, 3, 0.1, '×'],
      ],
    ],
    [
      t('Cherry trees'),
      [
        ['bloom', t('Blossoms on the trees'), 1, 0, 1, 0.05, 'ratio'],
        ['branches', t('Trees moving in the wind'), 1, 0, 3, 0.1, '×'],
        ['petals', t('Falling petals'), 44, 0, 240, 2, ''],
        ['breeze', t('Strength of the breeze'), 1, 0, 4, 0.1, '×'],
        ['carpet', t('Carpet of petals'), 22, 0, 100, 1, ' px'],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Sunrise in the button'), 1, 0, 4, 0.1, '×'],
        ['sway', t('Swaying buttons'), 1, 0, 5, 0.1, '×'],
        ['grow', t('Growth on hover'), 0.06, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Brush stroke on click'), 1, 0, 3, 0.1, '×'],
        ['crane', t('Paper crane around the pointer'), 1, 0, 3, 0.1, '×'],
        ['cat', t('Lucky cat'), 1, 0, 3, 0.1, '×'],
        ['row', t('Branch in blossom on the hovered row'), 1, 0, 3, 0.1, '×'],
        ['traffic', t('Uploads leaving on sky lanterns'), 1, 0, 6, 0.1, '×'],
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
        light: 0.6,
        petals: 8,
        carpet: 10,
        sway: 0.3,
        click: 0.5,
        crane: 0,
        branches: 0.4,
        row: 0.5,
        traffic: 0.5,
        lean: 0,
      },
    ],
    [t('Sunset'), { hour: 0.66 }],
    [t('Festival night'), { hour: 1, lanterns: 2, traffic: 2.5, light: 1 }],
    [t('Blizzard of petals'), { petals: 200, breeze: 2.4, branches: 1.4, carpet: 50, hour: 0.2 }],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1.05,
        clouds: 0.8,
        mist: 0.9,
        lanterns: 2.4,
        petals: 220,
        breeze: 2.6,
        branches: 1.5,
        carpet: 70,
        fill: 3,
        sway: 4,
        grow: 0.14,
        click: 2.4,
        crane: 2.2,
        cat: 2.2,
        row: 2.2,
        traffic: 5,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['season', t('Make the cherry trees bloom again')],
    ['fireworks', t('Fireworks')],
    ['luck', t('Bring good luck')],
    ['hanami', t('Everything turns into petals')],
  ],
};
