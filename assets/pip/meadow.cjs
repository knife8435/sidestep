// The little meadow in Sidestep's preview. Draw on the same 2 px grid as Pip.
// Run with node meadow.cjs. Uses the drawing and PNG helpers in generate.cjs.
const {Art,color,sprite}=require('./generate.cjs');
const fs=require('node:fs'),path=require('node:path');
const w=168,h=96;
const scene=new Art(w,h);
const save=(name,a)=>fs.writeFileSync(path.join(__dirname,name+'.png'),a.png());
const c=color;
const pt=(x,y,shade)=>scene.set(Math.round(x),Math.round(y),shade);
const row=(x,y,len,shade)=>{for(let i=0;i<len;i++)pt(x+i,y,shade)};
const col=(x,y,len,shade)=>{for(let i=0;i<len;i++)pt(x,y+i,shade)};
let seed=91;
function rand(){seed=seed*16807%2147483647;return seed/2147483647}
const roll=(min,max)=>min+Math.floor(rand()*(1+max-min));
const pick=arr=>arr[roll(0,arr.length-1)];
const clamp=n=>Math.max(0,Math.min(1,n));
function mix(a,b,t){
  t=clamp(t);
  const q=s=>Math.round(((a>>>s)&255)*(1-t)+((b>>>s)&255)*t);
  return ((q(24)<<24)|(q(16)<<16)|(q(8)<<8)|255)>>>0;
}
const quant=(t,n=8)=>Math.round(t*n)/n;
function box(x,y,ww,hh,shade){for(let j=0;j<hh;j++)row(x,y+j,ww,shade)}
function oval(x,y,rx,ry,shade) {
  for(let j=-ry;j<=ry;j++){
    const a=Math.floor(Math.sqrt(1-(j/(ry+.24))**2)*(rx+.25));
    row(x-a,y+j,a*2+1,shade);
  }
}
function line(points,x){
  for(let i=1;i<points.length;i++){
    const [xa,ya]=points[i-1],[xb,yb]=points[i];
    if(x<=xb)return Math.round(ya+(yb-ya)*(x-xa)/(xb-xa));
  }
  return points.at(-1)[1];
}

// Light moves from pale turquoise to apricot, with a dappled sunrise halo.
const sx=53,sy=22,cream=c('fff3cd'),luminous=c('fff8d7'),gold=c('ffdc97');
for(let y=0;y<72;y++)for(let x=0;x<w;x++){
  const sky=mix(c('9fddd6'),cream,quant(y/48,18));
  const halo=Math.hypot(x-sx,(y-sy)*1.04);
  pt(x,y,mix(sky,luminous,quant((39-halo)/27,9)*.91));
}
oval(sx,sy,11,11,luminous);oval(sx,sy,10,10,gold);
for(let j=-9;j<=10;j++){
  const a=Math.floor(Math.sqrt(1-(j/10.25)**2)*10.25);
  row(sx-a,sy+j,1+2*a,mix(c('ffb17c'),c('ffeb9e'),quant((j+9)/18,6)));
}
// Clouds built from plateaus, with quiet peach shadows beneath the caps.
function cloud(x,y,masses,left,right){
  const shadow=c('f7dbb3'),sunlit=c('fffae1'),warm=c('fff0ce');
  row(x+left,y,right-left+1,shadow);
  row(x+left+2,y-1,right-left-3,warm);
  for(const [px,rx,ry] of masses){
    for(let j=0;j<=ry;j++){
      const a=Math.floor(Math.sqrt(1-(j/(ry+.15))**2)*rx);
      row(x+px-a,y-j,a*2+1,j<2?warm:sunlit);
    }
  }
  row(x+left+roll(2,6),y+1,roll(6,12),warm);
  row(x+right-roll(5,11),y+1,roll(4,11),warm);
  row(x+right+3,y,roll(2,5),sunlit);
  row(x+left-6,y,roll(2,4),sunlit);
}
cloud(6,17,[[0,10,5],[7,8,7],[14,6,4],[20,5,2]],-15,30);
cloud(35,29,[[0,6,3],[6,5,4],[11,6,2],[22,7,1]],-11,32);
cloud(125,16,[[0,6,2],[8,8,5],[15,9,8],[23,6,4],[29,5,2]],-11,43);
cloud(135,27,[[0,5,2],[8,6,4],[12,8,2]],-18,31);
row(74,22,10,luminous);row(80,21,7,luminous);
row(98,12,8,luminous);row(104,11,6,luminous);
row(35,8,8,luminous);row(30,9,7,luminous);
function bird(x,y,s){
  const d=c('619c9d');pt(x,y,d);
  for(let z=1;z<=s;z++){pt(x-z,y-Math.ceil(z/2),d);pt(x+z,y-Math.ceil(z/2),d)}
}
bird(104,24,3);bird(112,21,2);bird(110,27,1);

// Mountain ridges. Each silhouette carries facets facing the warm light.
function ridge(points,low,high,shade,lit,depth,noise=1,tree=0){
  const heights=Array.from({length:w},(_,x)=>line(points,x)+Math.round((rand()-.5)*noise));
  for(let x=0;x<w;x++){
    const y=heights[x], lightSide=x<sx?-1:1;
    for(let j=y;j<74;j++){
      const ahead=heights[Math.max(0,Math.min(w-1,x-lightSide*4))]-y;
      const f=quant((j-y)/depth,6);
      const v=mix(high,low,f);
      const t=clamp((ahead+1)/4);
      const d=(j-y)<(7+Math.round(2*Math.sin(x*.7)))?mix(shade,lit,t):v;
      pt(x,j,mix(d,v,.28+.72*clamp(f)));
    }
  }
  if(tree>0)for(let x=0;x<w;x+=roll(1,3)){
    const n=roll(1,tree), y=heights[x];
    col(x,y-n,n+2,high);
    if(n>=3)row(x-1,y-1,3,high);
  }
}
ridge([[0,28],[11,32],[19,37],[29,30],[32,31],[40,38],[46,35],[53,41],[60,37],
  [80,45],[91,40],[103,34],[109,36],[117,30],[128,37],[134,32],[141,37],[157,26],[168,32]],
  c('f8e9c9'),c('b8d7c4'),c('add2c8'),c('d5e3be'),20);
ridge([[0,33],[9,29],[16,34],[26,41],[31,39],[46,45],[54,39],[69,45],[80,49],[95,45],[107,38],
  [119,41],[130,37],[137,39],[149,33],[168,42]],c('c5e1bf'),c('8ec5b4'),c('83b8ab'),c('b1d5ae'),17,1);
ridge([[0,40],[14,37],[31,47],[43,46],[62,52],[85,57],[110,48],[121,50],[140,40],[155,45],[168,39]],
  c('b8d9ad'),c('6eae9c'),c('67a897'),c('85bea3'),14,1,3);
ridge([[0,43],[14,47],[29,51],[40,55],[49,54],[63,59],[80,61],[109,57],[123,54],[136,51],[153,49],[168,43]],
  c('accea2'),c('599580'),c('4c927d'),c('7cb79b'),14,1,4);

// Dark evergreen boughs frame the scene. Tiered, asymmetric clusters catch
// little patches of filtered light on the valley-facing side.
const palettes=[
  ['477f75','548e7e','72a888','96b882','bad18c'],
  ['326b65','3b806b','56966c','81ae72','aed07d'],
  ['215451','296759','3c815e','639c5f','86b764'],
  ['174545','245a4f','31715c','4f8962','729c5f']
].map(p=>p.map(c));
function pine(x,bottom,height,spread,style){
  const [deep,base,leaf,light,glint]=palettes[style];
  const top=bottom-height, facing=x<84?1:-1;
  const trunk=spread>=11?3:spread>=6?2:1;
  box(x-1,top+3,trunk,height-3,deep);
  if(trunk>1)col(x+(facing>0?trunk-2:-1),bottom-11,12,c('7b7650'));
  const tiers=height>=42?7:height>=28?6:4;
  for(let i=tiers-1;i>=0;i--){
    const reach=Math.round((.21+.79*(i/(tiers-1)))*spread);
    const yy=top+Math.round(height*.78*(i+1)/tiers);
    const lift=Math.max(2,Math.floor(height*.56/tiers));
    const tip=i===0?top:yy-Math.round(height*1.55/tiers);
    for(let dx=-reach;dx<=reach;dx++){
      const u=Math.abs(dx)/reach;
      const offset=roll(0,1);
      const first=tip+Math.round((yy-tip)*Math.pow(u,.88))+offset;
      const last=yy+Math.round((1-u)*lift)+roll(-1,1);
      if(first>last)continue;
      col(x+dx,first,last-first+1,deep);
      col(x+dx,first,Math.max(1,last-first-1),dx*facing>0?leaf:base);
      if(dx*facing>=0&&rand()<.9)col(x+dx,first,roll(1,2),light);
      if(dx*facing>0&&rand()<.24)pt(x+dx,first,glint);
      if(dx*facing<0&&rand()<.35)pt(x+dx,first,leaf);
    }
  }
  col(x,top-1,3,leaf);
}
for(const args of [
  [34,63,17,4,0],[40,64,13,4,0],[126,64,17,4,0],[132,65,15,4,0],
  [27,65,28,7,1],[138,64,29,7,1],[148,65,37,9,1],[19,64,40,10,1],
  [6,68,55,13,2],[157,66,49,12,2],[-7,66,63,14,3],[171,69,68,15,3]
])pine(...args);

// A softly sloping meadow, warmer and brighter near the middle.
const edge=[[0,55],[10,57],[22,60],[32,60],[48,64],[58,63],[78,65],[93,64],[105,64],
  [118,62],[133,61],[145,60],[160,55],[168,54]];
const sunGrass=c('e8e792'),green=c('aed270'),mint=c('78b36b'),shadow=c('447e56');
for(let x=0;x<w;x++){
  const y0=line(edge,x)+roll(-1,0);
  const side=clamp(Math.abs(x-84)/85);
  for(let y=y0;y<h;y++){
    const v=(y-y0)/(h-y0);
    const rollOff=.14*Math.sin(x*.07+y*.26)+.08*Math.sin(x*.23+y*.7);
    const fall=quant(v*.87+side**2*.65+rollOff-.12,9);
    const a=fall<.45?mix(sunGrass,green,fall/.45):mix(green,mint,(fall-.45)/.52);
    const b=mix(a,shadow,(fall-1)*1.35);
    pt(x,y,b);
  }
}
for(let i=0;i<620;i++){
  const x=roll(0,167),y=roll(55,95);
  if(y<line(edge,x))continue;
  const base=scene.get(x,y);
  const glow=rand()>.50;
  const dim=mix(base,glow?c('fff9be'):c('327864'),rand()*.32+.06);
  row(x,y,roll(1,4),dim);
  if(rand()>.87)pt(x+1,y-1,dim);
}
// Handfuls of low shrubs on the outer ridges.
function shrub(x,y,r){
  const dark=c('387852'),mid=c('528f53'),tip=c('80af60'),spark=c('9bc966');
  oval(x,y,r,Math.ceil(r*.62),dark);
  for(let i=0;i<r;i++){
    const dx=roll(-r+1,r-1), f=Math.sqrt(1-(dx/r)**2);
    const yy=y-Math.round(f*r*.43)+roll(-1,1);
    oval(x+dx,yy,roll(2,4),roll(1,3),mid);
    row(x+dx-1,yy-2,3,tip);
    if(rand()<.6)pt(x+dx,yy-2,spark);
  }
}
for(const args of [[0,61,10],[11,62,7],[20,63,4],[29,64,3],[141,64,4],[149,63,5],[160,60,8],[167,58,7]])shrub(...args);
// Little light flecks, tufts and flowering stems, denser near the picture edges.
const stalk=c('49824f'),leaf=c('66a355'),shade=c('306b53');
function tuft(x,y,n){
  const z=pick([stalk,leaf,mint,shade]);
  for(let i=0;i<n;i++){
    const dx=roll(-3,3), s=Math.sign(dx), k=roll(1,n);
    col(x+dx,y-k+1,k,z);pt(x+dx+s,y-k,z);
  }
}
for(let i=0;i<170;i++){
  const x=roll(0,w-1),y=roll(64,97);
  if(y<line(edge,x)||Math.abs(x-84)<28&&y<87)continue;
  if(rand()<.23+Math.abs(x-84)/155)tuft(x,y,roll(2,y>85?5:3));
}
const flowers=[
  [c('fffbda'),c('fffeeb'),c('ffac3e')],
  [c('ffdd5c'),c('fff39a'),c('f58847')],
  [c('ff9272'),c('ffb68c'),c('ffe379')],
  [c('fda992'),c('ffd7b3'),c('fa734e')]
];
function flower(x,y,n,kind){
  const [petal,bright,heart]=flowers[kind];
  if(n===0){pt(x,y,petal);if(rand()<.4)pt(x+1,y,bright);return}
  const height=n===1?roll(2,3):roll(4,6);
  col(x,y+1,height,stalk);
  row(x-1,y+height-1,3,leaf);
  if(n===2){pt(x-2,y+height-2,shade);pt(x+1,y+height-3,stalk)}
  row(x-1,y,3,petal);pt(x,y-1,bright);
  if(n===2){pt(x,y+1,petal);pt(x-1,y-1,bright)}
  pt(x,y,heart);
}
for(let i=0;i<68;i++){
  const x=roll(0,167),y=roll(63,95);
  if(y<line(edge,x)+1||Math.abs(x-84)<28&&y<84)continue;
  flower(x,y,0,pick([0,0,0,1,1,2]));
}
for(const args of [
  [5,70,1,1],[13,78,2,0],[19,74,1,0],[23,83,1,2],[28,77,1,1],[35,83,1,0],
  [42,72,1,0],[46,74,1,1],[51,87,1,1],[8,85,2,1],[14,88,2,2],[28,90,2,0],
  [39,89,1,1],[62,90,1,0],[112,87,1,1],[119,79,1,0],[125,74,1,1],[132,87,2,2],
  [137,84,2,1],[142,75,1,0],[150,81,1,2],[155,72,1,1],[159,80,2,0],[163,86,2,1],
  [149,89,2,0],[143,91,1,1],[121,92,1,0]
])flower(...args);
for(let x=0;x<w;x+=roll(2,5)){
  if(Math.abs(84-x)<32&&rand()<.7)continue;
  tuft(x,roll(95,98),roll(2,Math.abs(x-84)>57?7:4));
}
const meadow=scene.fit(336,192);
module.exports = {scene, mix};
function mock(r,i,px){
  const mockup=new Art(336,192).blit(meadow,0,0);
  const pip=sprite(r,i).fit(106,115);
  for(let y=0;y<pip.h;y++)for(let x=0;x<pip.w;x++){
    const rgba=pip.get(x,y),dx=x+px-53,dy=y+55;
    if(rgba)mockup.set(dx,dy,mix(mockup.get(dx,dy),rgba,(rgba&255)/255));
  }
  return mockup;
}
if(meadow.data.some(px=>(px&255)!==255))throw Error('Meadow should be fully opaque.');
if (require.main === module) {
  save('meadow',meadow);
  const preview=new Art(1008,768).blit(meadow,0,0,3)
    .blit(mock(2,2,87),0,576).blit(mock(0,0,168),336,576).blit(mock(1,6,249),672,576);
  save('meadow-preview',preview);
}
