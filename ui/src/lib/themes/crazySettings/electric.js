import { t } from '../../i18n/index.js';
import { framesGroup } from './frames.js';
import { glowGroup } from './glow.js';

export default {
  groups: [
    [
      t('Colors'),
      [
        ['hue', t('Main hue'), 188, 0, 360, 1, '°'],
        ['hue2', t('Second hue'), 288, 0, 360, 1, '°'],
        ['panel', t('Panel opacity'), 68, 20, 100, 1, ' %'],
        ['light', t('Background light'), 0.5, 0, 1.5, 0.05, 'ratio'],
      ],
    ],
    [
      t('Atom and plasma'),
      [
        ['atom', t('Size of the atom'), 0.3, 0.1, 0.6, 0.01, 'ratio'],
        ['threads', t('Threads of plasma'), 11, 0, 20, 1, ''],
        ['span', t('Reach of the threads'), 1.4, 0.2, 2, 0.05, 'ratio'],
        ['force', t('Power of the plasma'), 1, 0, 3, 0.1, '×'],
        ['electrons', t('Electrons'), 5, 0, 12, 1, ''],
        ['orbit', t('Speed of the electrons'), 1, 0, 5, 0.1, '×'],
        ['plasma', t('Plasma clouds'), 1, 0, 3, 0.1, '×'],
        ['flash', t('Glow of the lightning'), 0.3, 0, 1, 0.05, 'ratio'],
      ],
    ],
    [
      t('Buttons'),
      [
        ['fill', t('Plasma in the button'), 1, 0, 3, 0.1, '×'],
        ['grow', t('Growth on hover'), 0.08, 0, 0.4, 0.01, 'ratio'],
      ],
    ],
    framesGroup,
    glowGroup,
    [
      t('Madness'),
      [
        ['click', t('Lightning on click'), 1, 0, 3, 0.1, '×'],
        ['arcs', t('Arcs around the pointer'), 1, 0, 5, 0.1, '×'],
        ['reach', t('Reach of the arcs'), 120, 20, 500, 10, ' px'],
        ['row', t('Current around the hovered row'), 1, 0, 4, 0.1, '×'],
        ['hamster', t('Hamster'), 1, 0, 4, 0.1, '×'],
        ['traffic', t('Uploads running along wires'), 1, 0, 6, 0.1, '×'],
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
        threads: 6,
        span: 0.7,
        force: 0.6,
        electrons: 3,
        orbit: 0.5,
        plasma: 0.5,
        flash: 0,
        click: 0.4,
        arcs: 0.3,
        reach: 80,
        row: 0.4,
        traffic: 0.4,
        lean: 0,
        light: 0.3,
      },
    ],
    [t('Thunderstorm'), { hue: 226, hue2: 52, threads: 18, plasma: 2.4, flash: 0.6, click: 1.6 }],
    [t('Neon'), { hue: 318, hue2: 186, light: 0.8, force: 1.5 }],
    [
      t('Atom'),
      { hue: 132, hue2: 96, threads: 5, atom: 0.36, electrons: 12, orbit: 2, traffic: 4 },
    ],
    [
      t('Everything at once'),
      {
        panel: 50,
        light: 1.1,
        atom: 0.42,
        span: 2,
        threads: 20,
        force: 1.8,
        electrons: 12,
        orbit: 2.4,
        plasma: 2.2,
        flash: 0.6,
        fill: 2.4,
        grow: 0.16,
        click: 2.6,
        arcs: 4,
        reach: 340,
        row: 3,
        hamster: 2.4,
        traffic: 5,
        lean: 2.4,
      },
    ],
  ],
  actions: [
    ['storm', t('Thunderbolts')],
    ['blackout', t('Power cut')],
    ['hamster', t('Excite the hamster')],
  ],
};
