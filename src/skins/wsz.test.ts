import { describe, it, expect } from 'vitest';
import { zipSync, strToU8 } from 'fflate';
import { parseWsz, parseViscolor, parsePledit, disposeSkin, DEFAULT_VISCOLOR } from './wsz';

const toBuffer = (u8: Uint8Array): ArrayBuffer => u8.buffer.slice(u8.byteOffset, u8.byteOffset + u8.byteLength) as ArrayBuffer;

const fakeBmp = () => new Uint8Array([0x42, 0x4d, 1, 2, 3, 4, 5, 6]);

const viscolor = ['0,0,0, // background', '24,33,41, // dots', ...Array.from({ length: 22 }, (_, i) => `${i * 10},${255 - i * 10},${i} // colour ${i + 2}`)].join('\r\n');

const pledit = ['[Text]', 'Normal=#00FF00', 'Current=#FFFFFF', 'NormalBG=#000000', 'SelectedBG=#0000FF', 'Font=Arial'].join('\r\n');

describe('parseWsz', () => {
  it('finds files case-insensitively and ignores folders', () => {
    const zip = zipSync({
      'Skin/MAIN.BMP': fakeBmp(),
      'Skin/CButtons.bmp': fakeBmp(),
      'Skin/extra.png': fakeBmp(),
      'viscolor.txt': strToU8(viscolor),
      'pledit.txt': strToU8(pledit),
    });
    const skin = parseWsz(toBuffer(zip), 'Test.wsz');
    expect(skin.name).toBe('Test');
    expect(Object.keys(skin.images).sort()).toEqual(['cbuttons', 'extra', 'main']);
    expect(skin.images.main).toMatch(/^(blob:|data:image\/bmp)/);
    expect(skin.viscolor).toHaveLength(24);
    expect(skin.viscolor[0]).toBe('rgb(0,0,0)');
    expect(skin.viscolor[1]).toBe('rgb(24,33,41)');
    expect(skin.viscolor[2]).toBe('rgb(0,255,0)');
    expect(skin.viscolor[23]).toBe('rgb(210,45,21)');
    expect(skin.pledit).toEqual({ normal: '#00FF00', current: '#FFFFFF', normalBg: '#000000', selectedBg: '#0000FF', font: 'Arial' });
    disposeSkin(skin);
    expect(skin.images).toEqual({});
  });

  it('uses defaults when the text files are missing', () => {
    const skin = parseWsz(toBuffer(zipSync({ 'main.bmp': fakeBmp() })));
    expect(skin.viscolor).toEqual(DEFAULT_VISCOLOR);
    expect(skin.pledit.normal).toBe('#00FF00');
  });

  it('throws without main.bmp', () => {
    const zip = zipSync({ 'Skin/cbuttons.bmp': fakeBmp(), 'viscolor.txt': strToU8(viscolor) });
    expect(() => parseWsz(toBuffer(zip))).toThrow(/main\.bmp/);
  });

  it('throws a clear error for non-zip data', () => {
    expect(() => parseWsz(toBuffer(new Uint8Array([1, 2, 3, 4])))).toThrow(/skin/i);
  });
});

describe('parseViscolor', () => {
  it('falls back to defaults for missing or broken lines', () => {
    const colours = parseViscolor('1,2,3\n\n// only a comment\n4,5\n300,-5,7');
    expect(colours[0]).toBe('rgb(1,2,3)');
    expect(colours[1]).toBe(DEFAULT_VISCOLOR[1]); // "4,5" has too few numbers
    expect(colours[2]).toBe('rgb(255,0,7)');
    expect(colours[3]).toBe(DEFAULT_VISCOLOR[3]);
    expect(colours).toHaveLength(24);
  });
});

describe('parsePledit', () => {
  it('reads keys case-insensitively and normalises colours', () => {
    const p = parsePledit('[text]\nnormal=00ff00\nCURRENT=#abcdef\nnormalbg=#101010\n');
    expect(p.normal).toBe('#00FF00');
    expect(p.current).toBe('#ABCDEF');
    expect(p.normalBg).toBe('#101010');
    expect(p.selectedBg).toBe('#0000C6');
    expect(p.font).toBeUndefined();
  });
});
