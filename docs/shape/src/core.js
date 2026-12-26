// 画像素材なし。輪郭を塗り分けて高さに直し、光の当たり方を1画素ずつ計算する
let W,H,S=2,L={},discs=[],T;
const MET={silver:[214,218,220],gold:[232,190,98],copper:[226,142,98],brass:[196,186,112],patina:[122,182,156],steel:[142,172,206],violet:[184,154,204],hot:[250,62,40],cap:[222,219,211]};
const rgb=c=>`rgb(${MET[c]||c})`;
function init(w,h){W=w;H=h;for(const k of['K','G','M','C','H','T']){const c=document.createElement('canvas');c.width=W*S;c.height=H*S;const g=c.getContext('2d',{willReadFrequently:true});g.scale(S,S);g.lineJoin='round';L[k]=g}T=L.T}
const rr=(g,x,y,w,h,r)=>{g.beginPath();g.roundRect(x,y,w,h,r)};
const fillR=(k,x,y,w,h,r,c='#fff')=>{L[k].fillStyle=c;rr(L[k],x,y,w,h,r);L[k].fill()};
const path=(k,p,c='#fff',lw=0,cap='butt')=>{const g=L[k];if(lw){g.lineWidth=lw;g.lineCap=cap;g.strokeStyle=c;g.stroke(p)}else{g.fillStyle=c;g.fill(p)}};
const text=(s,x,y,z,c='#E9E4DA',a='left',w=500)=>{T.font=`${w} ${z}px "Noto Sans CJK JP"`;T.textAlign=a;T.fillStyle=c;T.fillText(s,x,y)};
const SOFT='#B5AEA2',INK='#EFEAE0',DARK='#24211D';
function box(a,w,h,r){const b=new Float32Array(a.length),n=2*r+1;for(let y=0;y<h;y++){let s=0,o=y*w;for(let i=-r;i<=r;i++)s+=a[o+Math.min(w-1,Math.max(0,i))];for(let x=0;x<w;x++){b[o+x]=s/n;s+=a[o+Math.min(w-1,x+r+1)]-a[o+Math.max(0,x-r)]}}
 const c=new Float32Array(a.length);for(let x=0;x<w;x++){let s=0;for(let i=-r;i<=r;i++)s+=b[x+w*Math.min(h-1,Math.max(0,i))];for(let y=0;y<h;y++){c[x+y*w]=s/n;s+=b[x+w*Math.min(h-1,y+r+1)]-b[x+w*Math.max(0,y-r)]}}return c}
const blur=(a,r)=>box(box(a,W*S,H*S,r),W*S,H*S,r);
const env=t=>{const k=[[-1,.42],[-.55,.38],[-.2,.62],[.05,.86],[.3,1.02],[.55,1.34],[.72,1.22],[1,.9]];if(t<=-1)return .42;for(let i=1;i<k.length;i++)if(t<=k[i][0]){const u=(t-k[i-1][0])/(k[i][0]-k[i-1][0]),v=u*u*(3-2*u);return k[i-1][1]+(k[i][1]-k[i-1][1])*v}return .9};
const hash=(x,y)=>{let n=Math.imul(x|0,374761393)+Math.imul(y|0,668265263);n=Math.imul(n^(n>>>13),1274126177);return((n^(n>>>16))>>>0)/4294967296};
function render(){const w=W*S,h=H*S,N=w*h;const al=k=>{const d=L[k].getImageData(0,0,w,h).data,a=new Float32Array(N);for(let i=0;i<N;i++)a[i]=d[i*4+3]/255;return[a,d]};
 const[K]=al('K'),[G]=al('G'),[M,Md]=al('M'),[C,Cd]=al('C'),[Ho]=al('H');
 const kb=blur(K,2),gb=blur(G,2),mb1=blur(M,1),mb2=blur(M,4),cb=blur(C,3),cs=blur(C,9),ks=blur(K,4),h1=blur(Ho,7),h2=blur(Ho,26);
 const out=new ImageData(w,h),o=out.data;const dn=(a,i,k)=>[(a[i+1]-a[i-1])*k,(a[i+w]-a[i-w])*k];
 for(let y=0;y<h;y++)for(let x=0;x<w;x++){const i=Math.min(h-2,Math.max(1,y))*w+Math.min(w-2,Math.max(1,x));
  // 地金：四分一（銀と銅の合金）の、落ち着いた灰褐色
  const v=1.1-.26*(y/h)+.05*Math.sin(x/w*3.1),gr=(hash(x>>3,y)-.5)*2.4+(hash(x,y)-.5)*2;
  let r=61*v+gr,g=57*v+gr,b=52*v+gr;
  const mul=f=>{r*=f;g*=f;b*=f},mix=(R,Gg,B,a)=>{r+=(R-r)*a;g+=(Gg-g)*a;b+=(B-b)*a};
  // 影
  const up=(q,dx,dy)=>{const X=Math.max(0,x-dx),Y=Math.max(0,y-dy);return q[Y*w+X]};
  mul(1-.5*up(ks,1,5)*(1-K[i]));
  if(K[i]>0){const[dx,dy]=dn(kb,i,3);mix(80*v+gr,75*v+gr,69*v+gr,K[i]);mul(1+K[i]*(dx*.35+dy*.95)*.62)}
  // つまみ
  for(const d of discs){const px=x/S-d.x,py=y/S-d.y,q=Math.hypot(px,py);if(q>d.r*1.7)continue;
   const sq=Math.hypot(px-d.r*.06,py-d.r*.2);if(q>d.r-.5)mul(1-.62*Math.pow(Math.max(0,1-Math.max(0,sq-d.r*.86)/(d.r*.5)),2));
   const a=Math.min(1,Math.max(0,(d.r-q)*S+.5));if(!a)continue;const t=Math.atan2(py,px);
   const lobe=Math.pow(Math.abs(Math.cos(t+2.25)),7)*.62+Math.pow(Math.abs(Math.cos(t+.72)),16)*.24,ring=(hash(Math.round(q*S*1.0),7)-.5)*.10;
   let f=.60+lobe+ring;let R=134,Gg=129,B=121;const e=d.r-q,bev=d.r*.075;
   if(e<bev){const u=(-px*.45-py*.9)/q;f=.72+.8*u;R=176;Gg=170;B=160}else if(e<bev+1)f*=.55;
   mix(R*f,Gg*f,B*f,a)}
  // 溝
  if(G[i]>0){const[dx,dy]=dn(gb,i,2.6);const s=up(gb,2,5);mix(27+4*v,25+4*v,22+4*v,G[i]*(.72+.28*(1-s)));}
  {const[dx,dy]=dn(gb,i,1.4);const lip=(1-G[i])*Math.max(0,-dy*.9-dx*.35);r+=lip*95;g+=lip*90;b+=lip*82}
  // はめ込んだ金属
  if(M[i]>.004){const j=i*4;let[ax,ay]=dn(mb1,i,.9),[bx,by]=dn(mb2,i,3.4);const nx=-(ax+bx),ny=-(ay+by),z=1/Math.hypot(nx,ny,1);
   const t=-(nx*.5+ny*.87)*z+.12;const f=env(t)*(1+.05*Math.sin(x*.006+y*.004))*(1+(hash(x>>5,y)-.5)*.05+(hash(x>>3,y+99)-.5)*.035)*(1+.09*Math.sin((x*.8+y*2.2)/(S*150))+.05*Math.sin((x-y*1.4)/(S*61)));
   const sp=Math.max(0,f-1.02)*1.1;mix(Md[j]*Math.min(f,1.1)+sp*140,Md[j+1]*Math.min(f,1.1)+sp*140,Md[j+2]*Math.min(f,1.1)+sp*135,M[i])}
  // フェーダーのつまみなど、浮いている金属
  mul(1-.72*up(cs,3,11)*(1-C[i]));
  if(C[i]>0){const j=i*4;const[dx,dy]=dn(cb,i,2.8);const t=(dx*.4+dy*.95);const f=Math.max(.35,.86+t*.75);mix(Cd[j]*f,Cd[j+1]*f,Cd[j+2]*f,C[i])}
  // 赤熱
  if(h2[i]>0){r+=h1[i]*70+h2[i]*120;g+=h1[i]*8+h2[i]*14;b+=h1[i]*8+h2[i]*6}
  const j=(y*w+x)*4;o[j]=r;o[j+1]=g;o[j+2]=b;o[j+3]=255}
 const c=document.createElement('canvas');c.width=w;c.height=h;c.style.cssText=`display:block;width:${W}px;height:${H}px`;const g=c.getContext('2d');g.putImageData(out,0,0);g.drawImage(L.T.canvas,0,0);document.body.style.margin=0;document.body.append(c)}
// ---- 部品 ----
const P=s=>new Path2D(s);
const glyph={play:(x,y,z)=>P(`M${x-z*.36} ${y-z*.48}L${x+z*.5} ${y}L${x-z*.36} ${y+z*.48}Z`),stop:(x,y,z)=>P(`M${x-z*.4} ${y-z*.4}h${z*.8}v${z*.8}h${-z*.8}Z`),rec:(x,y,z)=>{const p=new Path2D;p.arc(x,y,z*.45,0,7);return p}};
function loopG(x,y,z,c){const w=z*.62,h=z*.34,g=T;g.strokeStyle=c;g.fillStyle=c;g.lineWidth=z*.13;g.lineCap='butt';
 g.beginPath();g.moveTo(x-w,y+h*.35);g.lineTo(x-w,y-h*.2);g.quadraticCurveTo(x-w,y-h,x-w*.4,y-h);g.lineTo(x+w*.45,y-h);g.stroke();g.beginPath();g.moveTo(x+w*.35,y-h-z*.24);g.lineTo(x+w*.95,y-h);g.lineTo(x+w*.35,y-h+z*.24);g.fill();
 g.beginPath();g.moveTo(x+w,y-h*.35);g.lineTo(x+w,y+h*.2);g.quadraticCurveTo(x+w,y+h,x+w*.4,y+h);g.lineTo(x-w*.45,y+h);g.stroke();g.beginPath();g.moveTo(x-w*.35,y+h-z*.24);g.lineTo(x-w*.95,y+h);g.lineTo(x-w*.35,y+h+z*.24);g.fill()}
// ボタン。切＝素の板に記号。入＝板の全体に金属が入り、記号は濃くなる
function btn(kind,x,y,w,h,on,met,z){z=z||h*.5;const cx=x+w/2,cy=y+h/2,r=Math.min(6,h*.16);
 if(on){fillR('G',x-1,y-1,w+2,h+2,r+1);fillR('M',x+.5,y+.5,w-1,h-1,r,rgb(met));if(met=='hot')fillR('H',x,y,w,h,r)}else fillR('K',x,y,w,h,r);
 const c=on?DARK:(kind=='rec'?'#E8705A':INK);
 if(kind=='loop')loopG(cx,cy,z,c);else if(glyph[kind]){T.fillStyle=c;T.fill(glyph[kind](cx,cy,z))}
 else if(kind=='power'){T.strokeStyle=c;T.lineWidth=z*.13;T.lineCap='round';T.beginPath();T.arc(cx,cy+z*.04,z*.4,-.9,Math.PI+.9);T.stroke();T.beginPath();T.moveTo(cx,cy-z*.52);T.lineTo(cx,cy-z*.05);T.stroke()}
 else text(kind,cx,cy+z*.36,z,c,'center',700)}
const env01=(i,n,s)=>{const t=i/n*(n/90);return Math.min(1,.12+.9*Math.abs(Math.sin(t*9.1+s)*Math.sin(t*23+s*2)*.62+Math.sin(t*51+s*3)*.42)*(.72+.28*Math.sin(t*140+s)))};
function wave(x,y,w,h,s,met,{fi=0,fo=0,mute,hits}={}){const n=Math.round(w/2);let a='',b='';for(let i=0;i<=n;i++){const px=x+w*i/n;let e=hits?Math.max(.05,Math.exp(-((px-x)%hits)/(hits*.23))*(.7+.3*Math.sin(Math.floor((px-x)/hits)*2.1+s))):env01(i,n,s);if(fi&&px<x+fi)e*=(px-x)/fi;if(fo&&px>x+w-fo)e*=(x+w-px)/fo;e=Math.max(e*h/2,1);a+=(i?'L':'M')+px+' '+(y-e);b=`L${px} ${y+e}`+b}const p=P(a+b+'Z');
 path('G',p,'#fff',1.6);path('G',p);if(!mute)path('M',p,rgb(met))}
function clip(x,y,w,h,name,s,met,o={}){const hd=o.hd||22;fillR('K',x,y,w,h,4);if(o.mute){fillR('G',x+2,y+2,w-4,hd-2,3);}else{fillR('G',x+1,y+1,w-2,hd,3);fillR('M',x+1.5,y+1.5,w-3,hd-1,3,rgb(met))}
 text(name,x+9,y+1+hd/2+(o.fz||14)*.37,o.fz||14,o.mute?SOFT:DARK,'left',700);if(o.mute)text('ミュート',x+w-8,y+1+hd/2+(o.fz||14)*.37,o.fz||14,SOFT,'right');wave(x+3,y+hd+(h-hd)/2,w-6,(h-hd)*.8,s,met,o);
 if(o.sel){const g=T;g.strokeStyle='#FFFDF6';g.lineWidth=2.5;rr(g,x-3,y-3,w+6,h+6,6);g.stroke()}}
const TAU=Math.PI/180;
function knob(x,y,r,v,met,name,val,o={}){const a0=135*TAU,a1=405*TAU,a=a0+(a1-a0)*v,R=r*1.3,t=r*.13;const A=(s,e)=>{const p=new Path2D;p.arc(x,y,R,s,e);return p};
 path('G',A(a0,a1),'#fff',t+2);const s=o.center?(a0+a1)/2:a0;if(!o.off&&Math.abs(a-s)>.01)path('M',A(Math.min(s,a),Math.max(s,a)),rgb(met),t);
 for(let i=0;i<=10;i++){const q=a0+(a1-a0)*i/10,l=i%5?r*.08:r*.16;T.strokeStyle=SOFT;T.lineWidth=Math.max(1,r*.03);T.beginPath();T.moveTo(x+Math.cos(q)*(R+r*.15),y+Math.sin(q)*(R+r*.15));T.lineTo(x+Math.cos(q)*(R+r*.15+l),y+Math.sin(q)*(R+r*.15+l));T.stroke()}
 discs.push({x,y,r});const p=P(`M${x+Math.cos(a)*r*.38} ${y+Math.sin(a)*r*.38}L${x+Math.cos(a)*r*.84} ${y+Math.sin(a)*r*.84}`);path('G',p,'#fff',r*.13+2,'round');path('M',p,'rgb(250,246,236)',r*.12,'round');
 const z=o.fz||15;if(name)text(name,x,y-r*1.72,z,SOFT,'center');if(val)text(val,x,y+r*1.42+z*.6,z*1.12,INK,'center',700)}
const pos=d=>d>=0?.75+d/6*.25:d>-10?.5+.025*(d+10):d>-20?.3+.02*(d+20):d>-40?.1+.01*(d+40):Math.max(0,.1+(d+40)*.005);
function fader(x,y,h,d,met,lv,o={}){const Y=q=>y+h*(1-pos(q)),k=o.k||1;fillR('G',x-3*k,y-4,6*k,h+8,3*k);
 for(const q of[6,0,-10,-20,-40]){T.fillStyle=q?SOFT:INK;T.fillRect(x+18*k,Y(q)-.6,(q?6:9)*k,1.3);text(q>0?'+6':q+'',x+(o.nx||43*k),Y(q)+4*k,(o.fz||11),q?SOFT:INK,'center')}
 const mx=x+58*k;[0,1].forEach(i=>{const X=mx+i*10*k,l=o.mute?-99:lv-i*1.6;fillR('G',X,y-3,8*k,h+6,2);if(l>-60){const Yy=Math.max(y,Y(l));fillR('M',X+1,Yy,8*k-2,y+h+2-Yy,1.5,rgb(met));if(l>0){fillR('M',X+1,y-2,8*k-2,Y(0)-y,1.5,rgb('hot'));fillR('H',X+1,y-2,8*k-2,Y(0)-y,1)}}});
 const c=Y(d),w=30*k,hh=46*k;fillR('C',x-w/2,c-hh/2,w,hh,4*k,rgb('cap'));T.fillStyle='rgba(30,27,23,.28)';for(const j of[-14,-9,9,14])T.fillRect(x-w/2+4*k,c+j*k,w-8*k,1.2*k);T.fillStyle=DARK;T.fillRect(x-w/2+1,c-1.4*k,w-2,2.8*k)}
