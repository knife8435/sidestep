// Pip, the sidestepping red panda. Original pixel art for Sidestep.
// Regenerate all assets with Node 18+ and "node generate.cjs". No npm modules.
const fs = require('node:fs');
const zlib = require('node:zlib');
const path = require('node:path');
const write = (name, bytes) => fs.writeFileSync(path.join(__dirname, name), bytes);

// Tiny indexed-colour drawing kit. A unit is one logical sprite pixel.
const pal = {
  k:'241928', d:'382230', b:'5b3038', m:'7a4140', l:'ad5750',
  v:'883237', r:'be482b', s:'dd5b28', o:'f17a30', a:'ffa346', h:'ffcd79',
  f:'fff5d8', w:'ffffff', c:'ffdfae', t:'e9a87d', p:'ed7b63', n:'ffb798',
  u:'13404c', j:'1b6970', e:'18988a', g:'43d3ac', y:'95f5ca',
  q:'f5a832', z:'ffda54', x:'38173042', X:'38173029', B:'1e2432',
  S:'f9f4ea', G:'8ab9a9', M:'d5e3e0', A:'585d8e', T:'091116',
  C:'79caff',D:'307da5',L:'c2f6ff',H:'545270',V:'74759a',I:'b2b9df'
};
const color = s => parseInt(s.length===6 ? s+'ff' : s,16)>>>0;
const rgb = Object.fromEntries(Object.entries(pal).map(([k,v])=>[k,color(v)]));
const col = x => typeof x==='string' ? rgb[x] : x;
class Art {
  constructor(w=48,h=52,fill=0){
    this.w=w; this.h=h; this.data=new Uint32Array(w*h).fill(col(fill));
  }
  get(x,y){return (x<0||y<0||x>=this.w||y>=this.h) ? 0 : this.data[y*this.w+x];}
  set(x,y,c){if(x>=0&&x<this.w&&y>=0&&y<this.h)this.data[y*this.w+x]=col(c);}
  pen(ox=0,oy=0,s=1) {
    const p=(x,y,c)=>this.set(ox+s*x,oy+y,c);
    p.at=(x=0,y=0,f=1)=>this.pen(ox+s*x,oy+y,s*f);
    p.row=(x,y,r,c)=>{for(let i=x;i<=r;i++)p(i,y,c);};
    p.rect=(x,y,w,h,c)=>{for(let i=0;i<h;i++)p.row(x,y+i,x+w-1,c);};
    p.span=(y,rows,c)=>rows.forEach((r,i)=>{
      if(r==null)return;
      if(typeof r==='number')p.row(-r,y+i,r,c);
      else p.row(r[0],y+i,r[1],r[2]||c);
    });
    p.stamp=(x,y,art)=>art.forEach((l,j)=>[...l].forEach((c,i)=>{
      if(c!=='.'&&c!==' '){if(!rgb[c]) throw Error('Unknown colour '+c); p(x+i,y+j,c);}
    }));
    return p;
  }
  blit(other,dx,dy,zoom=1,flip=false){
    for(let y=0;y<other.h;y++)for(let x=0;x<other.w;x++){
      const c=other.get(flip?other.w-1-x:x,y); if(!c)continue;
      for(let j=0;j<zoom;j++)for(let i=0;i<zoom;i++)this.set(dx+x*zoom+i,dy+y*zoom+j,c);
    }
    return this;
  }
  fit(w,h){
    const a=new Art(w,h);
    for(let y=0;y<h;y++)for(let x=0;x<w;x++)
      a.set(x,y,this.get(Math.floor((x+.5)*this.w/w),Math.floor((y+.5)*this.h/h)));
    return a;
  }
  outlined(c='k'){
    const a=new Art(this.w,this.h);
    for(let y=0;y<this.h;y++)for(let x=0;x<this.w;x++){
      const t=this.get(x,y);
      if(t)a.set(x,y,t);
      else if(this.get(x-1,y)||this.get(x+1,y)||this.get(x,y-1)||this.get(x,y+1))a.set(x,y,c);
    }
    return a;
  }
  over(bg){ // Flatten a sprite against a colour swatch, preserving the shadow.
    const out=new Art(this.w,this.h);
    for(let i=0;i<this.data.length;i++){
      const c=this.data[i], a=(c&255)/255;
      const mix=shift=>Math.round(((c>>>shift)&255)*a+((col(bg)>>>shift)&255)*(1-a));
      out.data[i]=(mix(24)<<24)|(mix(16)<<16)|(mix(8)<<8)|255;
    }
    return out;
  }
  png(){
    const u32=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n>>>0);return b;};
    const chunk=(k,buf)=>{
      const d=Buffer.concat([Buffer.from(k),buf]);
      let crc=-1;
      for(const a of d){crc^=a;for(let i=0;i<8;i++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);}
      return Buffer.concat([u32(buf.length),d,u32(~crc)]);
    };
    const raw=Buffer.alloc((this.w*4+1)*this.h);
    for(let y=0,at=0;y<this.h;y++){
      at++;
      for(let x=0;x<this.w;x++,at+=4)raw.writeUInt32BE(this.get(x,y),at);
    }
    return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),
      chunk('IHDR',Buffer.concat([u32(this.w),u32(this.h),Buffer.from([8,6,0,0,0])])),
      chunk('IDAT',zlib.deflateSync(raw,{level:9})),chunk('IEND',Buffer.alloc(0))]);
  }
}

// Both ears sit behind the crown. The twitch has a separate, folded silhouette.
function ear(p,fold){
  if(fold) p.stamp(5,-14,[
    '.....kkkkk','...kkfffffkk','..kfffcccffk','.kfcbddddcfk',
    'kfcbdmmmbcck','kcdbmlpmbtk','kdbmppmbtk','kdbllmbbk','kkdddbbk','.kkkkkk'
  ]);
  else p.stamp(5,-18,[
    '.....kkk','...kkfffk','..kffffffk','.kffcccffk','kffcbdccfck',
    'kfcddddcfck','kcdbmmbdcck','kdbmlpmbdtk','kdbmppmbdtk','kdbllmbbdk',
    'kdbbbbdkk','.kkddkk','...kk'
  ]);
}
function eye(p,mode){
  if(mode==='blink')return p.stamp(-2,0,['.kkk.','kk.kk']);
  if(mode==='happy')return p.stamp(-2,-1,['.kkk.','kk.kk','k...k']);
  if(mode==='sad')return p.stamp(-2,0,['k...k','kk.kk','.kkk.']);
  if(mode==='squint')return p.stamp(-2,-1,['kkkkk','kwkkk','.kdk.']);
  if(mode==='doze')return p.stamp(-2,0,['k...k','.kkk.']);
  if(mode==='peek')return p.stamp(-2,0,['.kkk.','kwkkk','.kdk.']);
  p.stamp(-2,-2,['.kkk.','kwwkk','kwkkk','kkkkk','kbkmk','.kbk.']);
}
function face(p,opt={}){
  const {look=0,fold=0,mood='open',smile=false}=opt;
  const turn=look>=3;
  ear(p.at(0,opt.farEar||0,-1),fold===-1||fold===2);
  ear(p.at(0,opt.nearEar||0),fold===1||fold===2);
  // Broad cheek ruffs, with a small tuft of hair.
  p.span(-13,[[0,2],[-5,4],[-8,7],10,11,12,12,13,13,14,14,15,15,16,15,16,14,13,12,10,7,4],'k');
  p.span(-12,[[0,2],[-5,4],[-8,7],10,11,11,12,12,13,13,14,14,15,14,15,13,12,11,9,7,4],'v');
  p.span(-12,[[0,2],[-5,4],[-8,7],10,11,11,12,12,13,13,14,14,14,13,12,11,10,8,6,3],'o');
  // Reflected sunlight catches the upper-left edge of the fur.
  p.span(-11,[[-5,3],[-8,1],[-10,-3],[-11,-7],[-11,-9],[-12,-10],[-12,-11],[-13,-12],[-13,-12]],'a');
  p.row(-7,-10,-4,'h');p.row(-9,-9,-8,'h');p(1,-12,'a');
  p.stamp(-3+look,-9,['s.rrs','..rs.','..s..']);
  for(const side of [-1,1]){
    const q=p.at(0,0,side);
    const shift=side*look;
    q.span(-6,[[12,12],[10,12],[10,13],[9,13],[8,14],[8,14],[8,14],[7,14],[6,14],[5,13],[4,12],[2,11],[1,9],[0,6],[0,3]],'r');
    q.span(-4,[[12,12],[12,13],[11,13],[11,14],[10,14],[10,14],[9,14],[8,13],[6,11],[4,10],[3,8],[2,5]],'c');
    q.span(-3,[[12,12],[11,12],[11,13],[10,14],[10,13],[9,13],[9,12],[8,10],[6,9]],'f');
    q(13,1,'c');q(14,1,'v');q(14,2,'t');q(13,3,'t');q.row(11,4,12,'t');
    q(13,-4,'k');q(15,-2,'k');q(14,-2,'v');
    if(turn&&side<0){
      q.span(-4,[[10,11],[9,12],[8,11],[8,11],[8,11],[7,11],[7,11],[6,10],[5,9],[4,8]],'f');
    }
    const mask=q.at(shift-(turn&&side>0?1:0),0);
    mask.span(-4,[[5,7],[4,8],[3,9],[3,9],[3,9],[3,9],[4,9],[4,8],[4,7],[3,6]],'s');
    mask.span(-3,[[5,7],[4,8],[4,8],[3,9],[3,9],[4,8],[4,8],[4,7],[4,5]],'r');
    mask.span(-6,[[5,7],[4,8],[5,7]],'f');mask(8,-5,'c');
    mask.row(8,2,10,'p');mask.row(9,2,10,'n');
    mask.row(8,3,9,'p');
  }
  const snout=p.at(look+(turn?1:0),0);
  snout.span(1,[2,3,4,4,4,4,3,2],'c');
  snout.span(1,[2,3,4,4,4,3,2],'f');
  snout.row(-1,2,1,'k');snout(0,3,'k');
  snout(-1,2,'b');
  if(mood==='sad')snout.stamp(-1,5,['kkk']);
  else if(mood==='sleep')snout.stamp(-1,4,['.k.','kdk','.k.']);
  else if(mood==='doze')snout.stamp(-2,4,['k...k','.kkk.']);
  else if(mood==='yawn')snout.stamp(-2,4,['.kkk.','kdddk','kmpmk','.kkk.']);
  else if(smile)snout.stamp(-2,4,['k.k.k','kkkkk','.kpk.','..k..']);
  else snout.stamp(-2,4,['k.k.k','.k.k.']);
  const eyes=mood==='sleep'?'sad':mood==='yawn'?'happy':mood;
  eye(p.at(-6+look+(opt.gaze||0),opt.eyeY||0),eyes);
  eye(p.at(6+look-(turn?1:0)+(opt.gaze||0),opt.eyeY||0),eyes);
}

function tail(p,{run,phase,step}){
  // The tip leads each sweep. Rings flex as the tail follows a stride.
  const seq=run?[0,-1,-3,-2,0,1,2,1]:[0,-1,-2,-1,0,1,0,-1];
  const d=seq[phase%8];
  if(!run) {
    p.span(14,[[-14,-6,'k'],[-14,-6,'s'],[-14,-6,'o'],[-14,-6,'r'],[-13,-6,'v'],[-12,-7,'k']]);
    const top=p.at(-24,3+d);
    top.stamp(0,0,[
      '....kkkk','..kkoaaokk','.koahhaoook','.kaooooossk',
      'koaossrrrsk','kosrvvmmmbk','ksvmmmbbbdk',
      'krmmbbbbsok','kmbbbboooosk','kdbbooaaossk',
      '.kbooaoossrvk','.krooosrvvmbk','..kssrvvmbbdk',
    ]);
    // Keep the base at the hip when the tip dips or flicks up.
    for(let y=14+d;y<=16;y++)p.stamp(-22,y,['ksrvvmbbbdo']);
    p.stamp(-22,17,[
      '.kvvmbbbdsoo','..kmbbbsoosrv','...kkdrrssrvk','.....kkkkkkk'
    ]);
  } else {
    const swept=[
      '....ooo','..oaaaoo','.oahhosr','oaaoosrv','ooossvmmooo',
      'osrvvmbbooaaooo','rvmmmbbooaaoossrrss','vmbbbbooosssrvvvmmss',
      '.bbdbooossrvvmmbbsoor','..ddossrrvmbbbdssrrv','....rrvvmbbbbdrvv',
      '.......vbbbbdrv'
    ];
    const layer=new Art(30,22);
    for(let y=0;y<swept.length;y++)[...swept[y]].forEach((c,x)=>{
      if(c!=='.')layer.set(2+x,4+y+Math.round(d*(1-x/20)+step*x/22),c);
    });
    const out=layer.outlined();
    for(let i=0;i<out.data.length;i++)if(out.data[i])p((i%30)-28,Math.floor(i/30)+2,out.data[i]);
  }
}

function body(p,{run,phase,step=0,lift=0,wave=null,jump=false}){
  // Soft chocolate coat, dark paws. A planted sole always rests on row 45.
  const cycle=phase%8;
  const legs=run?[
    [[-4,4],[2,0]], [[5,3],[-4,0]], [[10,2],[-9,3]], [[6,0],[-8,5]],
    [[2,0],[-4,4]], [[-4,0],[5,3]], [[-9,3],[10,2]], [[-8,5],[6,0]]
  ][cycle]:jump?[[-8,1],[8,1]]:[[-5,0],[5,0]];
  legs.forEach(([x,up],i)=>{
    const y=21-lift-up;
    const q=p.at(x,y);
    q.span(-6,[2,2,3,3,4,4,3],'k');
    q.span(-5,[1,2,2,3,3,2],'d');
    q.row(-2,-1,1,'b');q(-1,-2,'m');q.row(1,-2,2,'m');
    if(run&&i===0)q.row(-2,-1,1,'d');
    else q(2,-2,'l');
  });
  const q=p.at(0,step);
  q.span(6,[6,8,8,9,9,10,10,10,10,10,9,9,7,5],'k');
  q.span(7,[6,7,8,8,9,9,9,9,9,8,8,6,4],'d');
  q.span(8,[6,7,8,8,8,8,7,6,5,4,3],'b');
  q.span(9,[[2,7],[3,8],[5,9],[6,9],[7,9],[8,9],[7,8]],'r');
  q.span(8,[[-7,-4],[-7,-3],[-8,-4],[-8,-5],[-9,-6],[-9,-7],[-9,-8],[-9,-8],[-8,-7]],'s');
  q.span(11,[[-3,3],[-3,3],[-2,3],[-2,2],[-1,2],[0,1]],'m');
  if(run) {
    // The front arm goes opposite the near foot, foreshortening on the cross.
    const arm=[-5,2,6,2,-5,-8,-10,-8][cycle];
    const lead=[8,8,6,8,9,11,12,11][cycle];
    const high=[0,0,-1,0,0,0,-1,0][cycle];
    q.stamp(lead-3,10+high,[
      '..kkkk.','.kdbbbk','kdbbddk','kdbbddk','kddddk.','kdddk..','.kkk...'
    ]);
    q.stamp(arm-4,11+high,[
      '..kssrk.','.ksrrrbk','ksrmmmbk','krmmbbbk','kmbbbbdk','kbbbdddk','.kddddk.','..kkkk..'
    ]);
    return;
  }
  for(const side of [-1,1]){
    const hand=q.at(side*6,0,side);
    if(wave!=null&&side===1)continue;
    if(jump){
      hand.stamp(0,8,[
        '.....kkkk','...kkmbbbk','..krmmbbbk','.krmbbbddk','krmbbbddk','kmbbdddk.','kdbddkk..','.kkk.....'
      ]);
      continue;
    }
    hand.stamp(-3,10,[
      '...rrrk','..dbrrok','.kdbmmbk','kdbmmbdk','kdbbbbdk','kdbbbddk','.kdddbk.','..kkkk..'
    ]);
  }
  if(wave!=null){
    const arm=q.at(11,7);
    arm.stamp(-5,0,[
      '....kkkk','...kmbbbk','..kmbbdbk','.kdbbbbdk','kdbbbbddk',
      'kdbbbbbdk','kdbbbddk','kdbdddk','kdddk','.kkk'
    ]);
    arm.stamp(-1+wave,-4,[
      '..kkkk..','.kbbbbk.','kbnbbnbk','kbbbbbbk','kbbnnbbk','kbnnnnbk','kbbbbbdk','.kddbdk.','..kbbk..'
    ]);
  }
}

function scarf(p,{run,phase}){
  const wave=run?[0,-1,-2,-1,0,1,2,1][phase%8]:[0,0,-1,-1,0,0,0,0][phase%8];
  const flap=p.at(-6,9);
  if(run){
    const h=[1,1,1,1,0,0,0,-1,-1,-1,-1,0,0,1];
    for(let i=h.length-1;i>=0;i--){
      const px=-i,py=h[i]+Math.round(wave*i/14);
      flap.rect(px,py-3,1,6,'k');
      flap.rect(px,py-2,1,4,'j');
      flap.rect(px,py-2,1,3,'g');
      if(i===11||i===12)flap.rect(px,py-2,1,4,'z');
    }
  } else {
    flap.stamp(-7,0+wave,[
      '.....kkk','....kygk','...kygek','..kygejk','.kygejk.','kyzzejk.',
      'kgzzjk..','kejjk...','.kkk....'
    ]);
  }
  p.span(6,[8,9,9,9,8,6,3],'k');
  p.span(7,[8,8,8,7,5],'j');
  p.span(7,[7,8,7,5],'e');
  p.span(8,[[-6,7],[-6,6],[-3,4]],'g');
  p.row(-3,9,1,'y');
  p.stamp(-9,7,['.kkk.','kyggk','kgeek','kejjk','.kkk.']);
}

function sparkle(p,size){
  if(size===1)p(0,0,'z');
  if(size===2)p.stamp(-1,-1,['.q.','qzq','.q.']);
  if(size===3)p.stamp(-2,-3,['..r..','..q..','.qzq.','qzwzq','.qzq.','..q..','..r..']);
}
function foreground(p,row,i,o){
  if(row===3){
    sparkle(p.at(17,-10),[1,2,3,2][i]);
    sparkle(p.at(20,-6),[2,1,1,1][i]);
  }else if(row===4){
    if(i===2||i===1){
      sparkle(p.at(-19,-6),i===2?3:2);sparkle(p.at(18,-3),i===2?2:1);
      sparkle(p.at(14,4),i===2?1:2);
    }
  }else if(row===5){
    const y=[-10,-9,-8,-7,-5,-2,2,6][i], q=p.at(12,y);
    if(i===0)q.stamp(0,0,['.D.','DCD','.D.']);
    else if(i===7)q.stamp(0,0,['.C.','C.C']);
    else q.stamp(-1,0,['..D..','.DCD.','.DCD.','DCLCD','DLCCD','DCCCD','.DDD.']);
  }else if(row===6){
    // A single rising, hand-lettered sleep puff.
    const q=p.at(17,-11-2*i);
    if(i<=3)q.stamp(-2,-2,['jjjjj','...j.','..j..','.j...','jjjjj']);
    else if(i===4)q.stamp(-2,-2,['eeee','..e.','.e..','eeee']);
    else q.stamp(-1,-1,['ggg','.g.','ggg']);
  }else if(row===7){
    // Work mode. Little paws alternate key presses behind the display.
    const q=p.at(0,13);
    for(const s of [-1,1]){
      const lift=i%2===(s===1?0:1)?0:2;
      q.at(8*s,-lift,s).stamp(-2,0,['.kkkkk','kmbbbbk','kbbdbbk','.kdddk']);
    }
    q.span(0,[10,11,11,11,11,11,10,13,13,12],'k');
    q.span(1,[10,10,10,10,10,9],'H');
    q.row(-9,1,9,'I');q.row(-9,2,9,'V');
    q.row(-12,8,12,'V');q.row(-6,8,6,'I');
    q.stamp(-2,2,['..y..','.ygy.','yygyy','.ygy.','..y..']);
    q(10,8,i%2?'g':'y');
  }else if(row===8){
    const q=p.at([7,7,6,5,5,6][i],[0,-1,-1,0,1,1][i]);
    // Loupe with a large, magnified eye and glints in the glass.
    q.stamp(2,3,[
      '.kkk','kqqqk','kqqqkk','.kqqqk','..kqqqk','...kqqqk','....kqqk','.....kk'
    ]);
    q.span(-7,[2,4,5,6,6,7,7,7,7,7,6,6,5,4,2],'k');
    q.span(-6,[2,4,5,5,6,6,6,6,6,5,5,4,2],'j');
    q.span(-5,[2,3,4,4,5,5,5,4,4,3,2],'k');
    q.span(-4,[2,3,3,4,4,4,3,3,2],'o');
    q.span(-3,[2,3,3,3,3,3,2],'r');
    if(i===4)eye(q,'blink');
    else q.stamp(-3,-3,['..kkk..','.kwkkk.','kwwkkkk','kkkkkkk','kkkbbkk','.kbbbk.','..kkk..']);
    q.row(-2,-6,1,'y');q.row(-4,-5,-3,'g');q(-5,-4,'g');
    q(-3,-2,'w');q(-2,-3,'w');
    q.stamp(2,8,['.kkkkk.','kmbbbbk','kbbbddk','kbbbddk','.kdddk.','..kkk..']);
  }
}

function sprite(row,i){
  const run=row===1||row===2;
  const opt={run,phase:i,step:run?[0,-1,-2,-1,0,-1,-2,-1][i]:[0,-1,-1,0,0,0,0,0][i],
    look:run?4:0, mood:(!run&&i===4)?'blink':'open',fold:!run&&i===2?-1:0};
  let jump=0;
  if(row===3){
    opt.wave=[0,1,2,1][i];opt.smile=true;opt.fold=0;
    opt.mood=i===1||i===2?'happy':'open';
  }else if(row===4){
    jump=[0,3,7,3,0][i];opt.step=[2,0,0,0,1][i];opt.jump=i>0&&i<4;
    opt.smile=opt.jump;opt.fold=i===2?2:0;opt.mood=i===2?'happy':i===0?'squint':'open';
  }else if(row===5){
    opt.mood=i===0||i===7?'open':'sad';opt.fold=i===0||i===7?0:2;
    opt.step=[0,1,2,2,2,2,1,0][i];
  }else if(row===6){
    opt.mood='sleep';opt.fold=2;opt.step=[1,1,2,2,1,1][i];
  }else if(row===7){
    opt.step=[0,-1,0,-1,0,-1][i];opt.fold=i===3?1:0;
  }else if(row===8){
    opt.step=[0,-1,-1,0,0,0][i];opt.fold=i===1?-1:0;
  }
  const base=new Art(), p=base.pen(run?29:row===3?25:26,24-jump);
  const shadow=base.pen(run?28:25,45);
  if(jump>0)shadow.span(1,[10-jump,12-jump,9-jump],'X');
  else{shadow.span(0,[10,13,11],'X');shadow.span(0,[9,9],'x');}
  tail(p,opt);body(p.at(run?-2:0,0),opt);scarf(p.at(0,opt.step),opt);face(p.at(0,opt.step),opt);
  foreground(p,row,i,opt);
  return row===2 ? new Art().blit(base,0,0,1,true) : base;
}

// These optional app-only poses keep the public 8 x 9 atlas unchanged.
// Both glances plant the feet in the usual pose. Only the head turns.
function glance(i,direction){
  const a=new Art(),p=a.pen(26,24);
  const opt={
    phase:i,step:[0,0,-1,-1,-1,0][i],
    look:[2,3,4,4,4,3][i],gaze:[1,1,0,0,0,1][i],
    nearEar:[0,-1,-1,0,1,0][i],farEar:[0,0,1,1,0,0][i],
    fold:i===2?-1:0,mood:i===4?'blink':'open'
  };
  const shadow=a.pen(25,45);
  shadow.span(0,[10,13,11],'X');shadow.span(0,[9,9],'x');
  tail(p,opt);body(p,opt);scarf(p.at(0,opt.step),opt);
  face(p.at(direction*(opt.look>=3?1:0),opt.step,direction),opt);
  return a;
}

// Tucked-up hibernation pose. The flank rises as Pip inhales, then the
// cheek settles onto the curled tail a beat after the shoulders descend.
function curled(i,waking=false){
  const a=new Art();
  const shadow=a.pen(24,45);
  shadow.span(0,[16,19,14],'X');shadow.span(0,[14,13],'x');
  const breath=waking?i+1:[0,1,2,2,1,0][i];
  const back=a.pen(waking&&i===1?29:34,28-breath);
  back.span(-4,[3,5,6,7,8,9,10,10,11,11,11,11,11,11,11,11,10,10,9,8,7,5],'k');
  back.span(-3,[3,5,6,7,8,9,9,10,10,10,10,10,10,10,10,9,9,8,7,5],'v');
  back.span(-3,[3,5,6,7,8,9,9,9,9,9,8,7,5],'s');
  back.span(-3,[3,5,6,6,7,7,6,5],'o');
  back.row(0,-2,4,'a');back.row(3,-1,5,'a');
  back.span(2,[[-2,1],[-1,2],[0,3],[1,4],[2,5],[3,6]],'r');
  if(!waking||i===0){
    const haunch=a.pen(32,36);
    haunch.span(0,[11,11,11,11,11,10,10,9,7,4],'k');
    haunch.span(0,[10,10,10,10,10,9,9,7,4],'v');
    haunch.span(0,[[6,11],[6,11],[6,10],[6,10],[6,9],[6,8]],'r');
    haunch.span(0,[[8,11],[8,11],[7,10],[7,9]],'s');
    // The long ringed tail crosses below the chin and behind the visible paw.
    haunch.stamp(-15,4,[
      '..........kkkkk...','.....kkkkkrrvmbb..','..kkkoosssrvvmbbo.',
      '.ksoosssrvvmbbooss','ksrrssrvvmbboossrk','kkkkkkkkkkkkkkkkk.'
    ]);
  }
  const headRise=waking?[1,5][i]:[0,0,1,1,1,0][i];
  const hx=waking?21+i:21,hy=33-headRise;
  // Tie and folded band of the scarf peek out behind the sleeping head.
  const band=a.pen(hx+9,hy-5);
  band.stamp(0,0,[
    '....kkk','...kyggk','...kygek','...kygejk','...kgggjk','...kggejk',
    '...kgeejk','..kygeejk','..kgeejjk','.kygeejk','kygeejk','kgeejk','keejk','kjjk..'
  ]);
  if(waking&&i===1){
    const tummy=a.pen(24,36);
    tummy.span(-5,[9,11,12,13,14,14,14,14,13,11,10,8,7,6],'k');
    tummy.span(-4,[9,11,12,13,13,13,13,12,10,9,7,6],'b');
    scarf(tummy.at(0,-8),{run:false,phase:1});
  }
  face(a.pen(hx,hy),{
    fold:waking&&i===1?-1:2,
    mood:waking?(i===0?'peek':'yawn'):'doze',
    nearEar:!waking&&i===3?-1:0,farEar:!waking&&i===5?1:0
  });
  // Tucked paws sit on the same baseline as standing.
  const paws=a.pen(26,39);
  for(const s of (waking&&i===1?[-1,1]:[1]))paws.at(s*6,0,s).stamp(-3,0,[
    '..kkkkk.','.kbbbbbk','kdbmmmbk','kdbbbbmk','kdbbbdbk','kddddddk','.kkkkkk.'
  ]);
  const plume=a.pen(waking&&i===1?-3:0,0);
  if(waking&&i===1){
    plume.stamp(6,32,[
      '..kkkk..','.kaaaok.','koaaossk','koossrvk','ksrvvmbk','kvmmmbbk',
      'kmbbboosk','kbbbooosrk','.kbooosrvk','.koosrvmmbkk','..krvvmmbbbok',
      '...kkbbbboosk','.....kkrrrvk','.......kkkk.'
    ]);
  }else{
    const d=waking?1:[0,0,0,0,0,1][i];
    plume.stamp(4,34+d,[
      '..kkkkk','.koaaook','koahaoook','kaooosrrkk','koosrvvmbbkk',
      'kosvmmbbbbboook','ksvmbboooosoosvkk','krmbboaaosrvmmbbdkk',
      '.kbbbooosrvmbbbbooos','.kkossrvvmbbbboossrr','...kkvvbbbboossrrvv',
      '.....kkkkkkkkkkkkkk'
    ].slice(0,12-d));
    if(d)plume.row(9,45,22,'k');
  }
  return a;
}

function stretch(i){
  if(i<2)return curled(i,true);
  if(i===5)return sprite(0,0);
  const base=new Art(),p=base.pen(25,24);
  const step=[0,0,2,-2,-1,0][i];
  const o={phase:i,step,fold:i===2?1:0,mood:i===2?'yawn':i===3?'happy':'open',smile:i>2};
  const shade=base.pen(25,45);
  shade.span(0,[10,13,11],'X');shade.span(0,[9,9],'x');
  tail(p,o);body(p,o);
  for(const side of [-1,1]){
    const arm=p.at(0,step,side);
    if(i===3){
      arm.stamp(6,1,[
        '..........kkkk','.........kbbbbk','........kbnnbnbk','........kbbbbbbk',
        '........kbbnnbbk','.......kbbnnnnbk','.......kbbbbbdk','......kdbbbbdk',
        '.....krmbbbddk','....ksrmbbddk','...ksrmbbddk','..ksrmbbddk',
        '.ksrmbbbdk','krmbbbddk','kbbbddkk.','kdddkk...','.kkk.....'
      ]);
    }else{
      arm.stamp(5,i===2?9:7,[
        '.........kkkk','.......kkmbbbk','.....kkrmmbbbk','...kksrmmbbbdk','..ksrmbbbdddk',
        '.ksrmbbbddkk.','krmbbbddkk...','kbbbddkk.....','kdddkk.......','.kkk.........'
      ]);
    }
  }
  scarf(p.at(0,step),o);face(p.at(0,step),o);
  return base;
}
function personality(row,i){
  return row<2?glance(i,row===0?-1:1):row===2?curled(i):stretch(i);
}
function generatePersonality(){
  const image=new Art(6*192,4*208),preview=new Art(6*192,4*208);
  for(let r=0;r<4;r++){
    const distinct=new Set();
    for(let i=0;i<6;i++){
      const cel=personality(r,i);
      let foot=0;
      for(let y=0;y<52;y++)for(let x=0;x<48;x++)if(cel.get(x,y)){
        if(x===0||x===47||y===0||y===51)throw Error('Clipped extra row '+r+', frame '+i);
        if((cel.get(x,y)&255)===255)foot=Math.max(foot,y);
      }
      if(foot!==45)throw Error('Foot at '+foot+' in row '+r+' frame '+i);
      distinct.add(cel.png().toString('base64'));
      image.blit(cel,i*192,r*208,4);
      preview.blit(cel.over(r%2?'B':'S'),i*192,r*208,4);
    }
    if(distinct.size!==6)throw Error('Repeated personality cel in row '+r);
  }
  write('personality.png',image.png());
  write('personality-preview.png',preview.png());
}

const counts=[6,8,8,4,5,8,6,6,6];
function generate(){
const sheet=new Art(1536,1872);
const backgrounds=['S','B','G','A','M','T'];
const demo=new Art(192*6,208*3,'M');
const study=new Art(48*2*10,52*10,'S');
const contact=new Art(48*8*3,52*9*3,'S');
for(let r=0;r<counts.length;r++)for(let i=0;i<counts[r];i++){
  const sp=sprite(r,i),spriteRight=r===2?sprite(1,i):null;
  for(let y=0;y<52;y++)for(let x=0;x<48;x++)if(sp.get(x,y)){
    if(!x||x===47||!y||y===51)throw Error('Clipped art in row '+r+', frame '+i+' at '+x+','+y);
    if(r===2&&sp.get(x,y)!==spriteRight.get(47-x,y))throw Error('Mirror mismatch');
  }
  sheet.blit(sp,i*192,r*208,4);
  contact.blit(sp.over(r%2?'B':'S'),i*144,r*156,3);
  if(r<3&&i<6)demo.blit(sp.over(backgrounds[(r+i)%6]),i*192,r*208,4);
  if(r===0&&i===0||r===1&&i===6)study.blit(sp.over('S'),r*480,0,10);
}
write('spritesheet.png',sheet.png());
write('preview.png',demo.png());
write('contact.png',contact.png());
write('study.png',study.png());
write('pet.json',JSON.stringify({id:'pip',displayName:'Pip',description:'A rust-red panda with a mint scarf and quick feet.',spritesheetPath:'spritesheet.png'},null,2)+'\n');
}

// A tiny hand-drawn mark for the notification area, plus the full portrait.
// Small icon layers are uncompressed DIBs for System.Drawing on older Windows.
const tiny=[
  '..kk........kk..',
  '.kffk......kffk.',
  'kfcffkkkkkkffcfk',
  'kfbkoahaooorkbfk',
  'kdkaooossoooorkk',
  '.kooffooooffook.',
  '.kofffoooofffrk.',
  'kfowkkroorwkkofk',
  'kfckkkroorkkkcfk',
  'kffkkrffffrkkffk',
  '.kfpfffkkfffpfk.',
  '..kcffffffffck..',
  '...kgeccccgek...',
  '....kyggggek....',
  '.....keeejk.....',
  '......kkkk......'
];
const small=[
  '...kk..........kk...',
  '..kffk........kffk..',
  '.kffffk......kffffk.',
  '.kfcbbkkkkkkkkbbcfk.',
  '.kcbdoaahaooosodcck.',
  '.kdkoaaoossoooorkdk.',
  '..kaofffoooofffook..',
  '..koofffoooofffook..',
  '.kforkkkroorkkkrofk.',
  '.kfcskwkroorkwkscfk.',
  'kfffrkkkrccrkkkrfffk',
  '.kffprksfkkfskrpffk.',
  '..kcfpfkfkkfkfpfck..',
  '...kccffkffkffcck...',
  '....kkccffffcckk....',
  '....kkygccccgek.....',
  '.....kggegggejk.....',
  '......kjjeeejk......',
  '.......kkkkkk.......',
  '....................'
];
const medium=[
  '....kkk..........kkk....',
  '...kfffk........kfffk...',
  '..kfffffk......kfffffk..',
  '.kffccffk..kk..kffccffk.',
  '.kfcbddkkkkookkkkddbcfk.',
  '.kcdbbkoaahhaoooorkbdck.',
  '.kdbmkoaaooossoooorkbdk.',
  '..kkkaaoooossoooooorkk..',
  '...kaoffffooooffffook...',
  '..ksooffffooooffffoosk..',
  '..koorrrrroooorrrrrook..',
  '.kfoorkkkrosoorkkkroofk.',
  '.kffrkwkkroooorkwkkrffk.',
  'kfffrkkkkrccccrkkkkrfffk',
  '.kffprkbkrfkkfrkbkrpffk.',
  '.kccfprrfkfkkfkfrrpfcck.',
  '..kkccrfffkffkfffrcckk..',
  '....kkccffffffffcckk....',
  '.....kkgccccccccgjk.....',
  '.....kyggggeeeggejk.....',
  '......kgeggggggejk......',
  '.......kjjeeeejjk.......',
  '........kkkkkkkk........',
  '........................'
];
function portrait(size){
  const art=new Art(size,size);
  if(size<=24){
    // Draw small layers independently to keep pupils, nose and ears legible.
    const rows=size===16?tiny:size===20?small:medium;
    for(const row of rows)if(row.length!==size)throw Error('Icon row is '+row.length+' instead of '+size+': '+row);
    art.pen().stamp(0,0,rows);
  }else{
    const p=new Art(32,32);
    const pen=p.pen(16,18);
    pen.span(6,[8,9,9,9,8,6,3],'k');
    pen.span(7,[8,8,8,7,5],'j');
    pen.span(7,[7,8,7,5],'e');
    pen.span(8,[[-6,7],[-6,6],[-3,4]],'g');
    pen.row(-3,9,1,'y');
    pen.stamp(-9,7,['.kkk.','kyggk','kgeek','kejjk','.kkk.']);
    face(pen);
    for(let y=0;y<p.h;y++)if(p.get(31,y))p.set(31,y,'k');
    for(let y=0;y<size;y++)for(let x=0;x<size;x++)
      art.set(x,y,p.get(Math.floor((x+.5)*32/size),Math.floor((y+.5)*32/size)));
  }
  return art;
}
function iconDib(art){
  const n=art.w,w=4*Math.ceil(n/32);
  const raw=Buffer.alloc(40+n*n*4+n*w);
  raw.writeUInt32LE(40);
  raw.writeUInt32LE(n,4);raw.writeUInt32LE(n*2,8);
  raw.writeUInt16LE(1,12);raw.writeUInt16LE(32,14);
  raw.writeUInt32LE(n*n*4,20);
  for(let y=0;y<n;y++)for(let x=0;x<n;x++){
    const c=art.get(x,n-y-1),off=40+(y*n+x)*4;
    raw[off]=(c>>>8)&255;raw[off+1]=(c>>>16)&255;
    raw[off+2]=(c>>>24)&255;raw[off+3]=c&255;
    if(!(c&255))raw[40+n*n*4+y*w+(x>>>3)]|=128>>>(x&7);
  }
  return raw;
}
function icon(sizes){
  const head=Buffer.alloc(6+16*sizes.length);
  head.writeUInt16LE(1,2);head.writeUInt16LE(sizes.length,4);
  const frames=[];let offset=head.length;
  const sample=new Art(640,254,'S');
  const dark=new Art(640,127,'T');sample.blit(dark,0,127);
  let x=24;
  for(const [i,size] of sizes.entries()){
    const a=6+i*16, art=portrait(size), data=size>=128?art.png():iconDib(art);
    if(size<=96){
      const y=Math.floor((127-size)/2);
      sample.blit(art,x,y);sample.blit(art,x,y+127);x+=size+20;
    }
    head[a]=head[a+1]=size&255;
    head.writeUInt16LE(1,a+4);head.writeUInt16LE(32,a+6);
    head.writeUInt32LE(data.length,a+8);head.writeUInt32LE(offset,a+12);
    frames.push(data);offset+=data.length;
  }
  write('icons.png',sample.png());
  return Buffer.concat([head,...frames]);
}
if(require.main===module){
  generatePersonality();
  if(!process.argv.includes('--personality-only')){
    generate();
    write('Pip.ico',icon([16,20,24,32,40,48,64,96,128,256]));
  }
}
module.exports={Art,pal,color,rgb,col,sprite,portrait,counts,personality};
