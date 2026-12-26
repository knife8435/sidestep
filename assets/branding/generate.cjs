'use strict';
// Build the GitHub artwork directly from Pip. No fonts or npm packages needed.
const { Art, color, portrait, sprite } = require('../pip/generate.cjs');
const { scene, mix } = require('../pip/meadow.cjs');
const { writeFileSync } = require('node:fs');
const { join } = require('node:path');
const save = (name, art) => writeFileSync(join(__dirname, name + '.png'), art.png());

// Square, transparent sticker with an ivory rim for dark backgrounds.
const head = new Art(40, 40).blit(portrait(32), 4, 4);
const sticker = head.outlined(color('fff8df')).outlined(color('fff8df'));
save('logo', new Art(512, 512).blit(sticker, 16, 16, 12));

// Each letter uses 12 rows, including the descender on the p.
const type = {
  S: ['.######.', '########', '##....##', '##......', '#######.', '.#######', '......##', '##....##', '########', '.######.'],
  i: ['##','##','..','##','##','##','##','##','##','##'],
  d: ['.....##','.....##','.....##','.######','#######','##...##','##...##','##...##','#######','.######'],
  e: ['.......','.......','.......','.#####.','#######','##...##','#######','##.....','#######','.#####.'],
  s: ['.......','.......','.......','.######','#######','##.....','.#####.','.....##','#######','######.'],
  t: ['......','.##...','.##...','######','######','.##...','.##...','.##...','.#####','..####'],
  p: ['.......','.......','.......','######.','#######','##...##','##...##','##...##','#######','######.','##.....','##.....']
};
// A small hand-lettered caption. Add new glyphs here when changing the line.
const small = {
  A:[14,17,17,31,17,17,17], D:[30,17,17,17,17,17,30], E:[31,16,16,30,16,16,31],
  F:[31,16,16,30,16,16,16], I:[14,4,4,4,4,4,14], K:[17,18,20,24,20,18,17],
  N:[17,25,25,21,19,19,17], O:[14,17,17,17,17,17,14], P:[30,17,17,30,16,16,16],
  R:[30,17,17,30,20,18,17], S:[15,16,16,14,1,1,30], T:[31,4,4,4,4,4,4],
  W:[17,17,17,21,21,21,10]
};

const page = new Art(320, 160);
const ink = color('123834');
const cream = color('fff9dc');
const mint = color('a4f2c7');
const background = scene.fit(320, 182);
page.blit(background, 0, -9, 1, true);
function paste(art, x, y) {
  for (let v=0; v<art.h; v++) for (let u=0; u<art.w; u++) {
    const c=art.get(u,v);
    if (c) page.set(x+u,y+v,mix(page.get(x+u,y+v), c, (c&255)/255));
  }
}

// Wordmark with a dark green shadow and cream highlights.
const word = new Art(210, 52);
const pen = word.pen();
let width = 0;
for (const letter of 'Sidestep') {
  const lines = type[letter];
  lines.forEach((row,y) => [...row].forEach((dot,x) => {
    if (dot === '#') pen.rect(6+width+x*3, 5+y*3, 3, 3, y>7 ? color('ffe6a9') : cream);
  }));
  width += 3*lines[0].length + 3;
}
const baseline = 42;
const left = 23;
const border = word.outlined(ink).outlined(ink);
const relief = new Art(word.w,word.h);
for (let i=3;i>=0;i--) relief.blit(border,0,i);
// Close narrow gaps in the extrusion so the hills do not show through it.
for (let y=0;y<relief.h;y++) for (let x=0;x<relief.w;x++) {
  if (relief.get(x,y)) continue;
  if ((relief.get(x,y-1) && (relief.get(x,y+1) || relief.get(x,y+2))) ||
      (relief.get(x-1,y) && relief.get(x+1,y))) {
    relief.set(x,y,ink);
  }
}
page.blit(relief,left,baseline);
const caption = 'A DESKTOP PET FOR WINDOWS';
const banner = new Art(caption.length*6+13, 17);
const ribbon = banner.pen();
ribbon.rect(0,2,banner.w,13,ink);
ribbon.rect(2,0,banner.w-4,17,ink);
[...caption].forEach((ch,i)=>{
  if (ch === ' ') return;
  small[ch].forEach((bits,y)=>{
    for (let x=0;x<5;x++) if ((16>>x)&bits) ribbon(7+6*i+x,5+y,cream);
  });
});
page.blit(banner, left+6+Math.floor((width-3-banner.w)/2), 90);

// Pip dashes out of the way of a desktop pointer.
paste(sprite(1,6).fit(96,104), 201, 41);
const pointer = new Art(17,22);
pointer.pen().stamp(1,1,[
  '..............k','.............kk','............kwk','...........kwwk',
  '..........kwwwk','.........kwwwwk','........kwwwwwk','.......kwwwwwwk',
  '......kwwwwwwwk','.....kwwwwwwwwk','....kwwwwwwwwwk','...kwwwwwwwwwwk',
  '..kwwwwwwwwkwwk','.kkkkkkwwwkkkwk','......kwwwk..kk','.....kwwwk....k',
  '.....kwwwk.....','....kwwwk......','.....kkwk......','.......k.......'
]);
page.blit(pointer,178,109);
function sparkle(x,y,sz,shade) {
  const mark = page.pen(x,y);
  for(let i=-sz;i<=sz;i++){
    const r = Math.floor((sz-Math.abs(i))**2/sz);
    mark.row(-r,i,r,shade);
  }
}
sparkle(180,42,4,cream);
sparkle(188,37,2,mint);
sparkle(198,121,2,cream);
sparkle(278,55,3,cream);
save('social-preview',page.fit(1280,640));
