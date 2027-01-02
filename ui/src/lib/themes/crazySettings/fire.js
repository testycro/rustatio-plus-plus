import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Hue of the embers'), 14, 0, 360, 1, '°'],
        ['hue2', t('Hue of the flames'), 42, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Heat of the lava'), 0.5, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Hearth'),
      [
        ['flow', t('Speed of the lava'), 1, 0, 8, 0.2, '×'],
        ['crust', t('Crust on the lava'), 0.4, 0, 1, 0.05, 'ratio'],
        ['flames', t('Height of the flames'), 56, 0, 400, 4, ' px'],
        ['embers', t('Embers'), 1, 0, 6, 0.2, '×'],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Fire in the button'), 0.9, 0, 1.5, 0.05, 'ratio'],
        ['grow', t('Growth on hover'), 0.08, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Explosion on click'), 1, 0, 4, 0.1, '×'],
        ['torch', t('Torch of the pointer'), 1, 0, 4, 0.1, '×'],
        ['row', t('Flames on the hovered row'), 1, 0, 4, 0.1, '×'],
        ['sweet', t('Marshmallow'), 1, 0, 4, 0.1, '×'],
        ['traffic', t('Uploads turned into sparks'), 1, 0, 4, 0.1, '×'],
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
        flames: 20,
        embers: 0.4,
        click: 0.4,
        torch: 0.2,
        row: 0.4,
        traffic: 0.4,
        lean: 0,
        light: 0.4,
      },
    ],
    [
      t('Campfire'),
      { hue: 22, hue2: 38, light: 0.25, crust: 0.9, flames: 90, embers: 2.4, sweet: 2.2 },
    ],
    [t('Blue flame'), { hue: 222, hue2: 190, light: 0.9, crust: 0.6 }],
    [t('Witchcraft'), { hue: 282, hue2: 112, light: 0.8, crust: 0.3, flow: 3, embers: 2 }],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1.3,
        flow: 5,
        crust: 0.1,
        flames: 220,
        embers: 6,
        fill: 1.4,
        grow: 0.16,
        click: 3,
        torch: 4,
        row: 3,
        sweet: 2.4,
        traffic: 4,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['volcano', t('Eruption')],
    ['ignite', t('Burn everything')],
    ['toast', t('Set the marshmallow on fire')],
  ],
};
