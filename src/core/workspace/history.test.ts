import { expect, it } from 'vitest';
import { checkpointRows, historyTime } from './history';

const cp = { id: 'a', path: 'C:\\Dev\\bakery\\shop\\price.lua', timestamp: '', tool: 'review', existed: true };

it('limits checkpoints to the selected root, ignoring Windows case and separator differences', () => {
  const rows = checkpointRows([
    cp,
    { ...cp, id: 'b', path: 'C:/Dev/bakery-old/price.lua' },
    { ...cp, id: 'c', undone: true },
  ], 'c:/dev/BAKERY/');
  expect(rows).toEqual([{ cp, name: 'price.lua', relative: 'shop/price.lua', folder: 'shop', source: 'Scout' }]);
});

it('keeps distinct POSIX roots separate and preserves unknown source names', () => {
  const item = { ...cp, path: '/app/code.lua', tool: 'custom' };
  expect(checkpointRows([item], '/App')).toEqual([]);
  expect(checkpointRows([item], '/app')[0]).toMatchObject({ name: 'code.lua', folder: '', source: 'custom' });
  expect(historyTime('invalid')).toBe('Earlier');
});
