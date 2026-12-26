init(1600,1000);
// 上段
[['play',1,'patina','再生'],['stop',0,'','停止'],['rec',0,'hot','録音'],['loop',1,'silver','ループ']].forEach(([k,on,m,n],i)=>{const x=40+i*78;btn(k,x,24,66,46,on,m,24);text(n,x+33,90,13,SOFT,'center')});
text('37 . 2 . 1',560,66,42,INK,'center',500);text('小節　拍',560,90,13,SOFT,'center');text('01:24.50',800,66,42,INK,'center',500);text('時間',800,90,13,SOFT,'center');
text('120.00',1010,62,26,INK,'center');text('テンポ',1010,90,13,SOFT,'center');text('4 / 4',1120,62,26,INK,'center');text('拍子',1120,90,13,SOFT,'center');text('Am',1210,62,26,INK,'center');text('キー',1210,90,13,SOFT,'center');
text('マスター音量',1330,48,13,SOFT);[0,1].forEach(i=>{fillR('G',1330,58+i*12,230,9,2);fillR('M',1331,59+i*12,172-i*9,7,1.5,rgb('silver'))});text('-6.2 dB',1560,48,14,INK,'right',700);
// タイムライン
const TR=[['ドラム','silver',{}],['ベース','copper',{}],['ギター','brass',{m:1}],['ピアノ','patina',{}],['ボーカル','gold',{sel:1,over:1}],['コーラス','violet',{}]];
const X0=270,X1=1570,Y0=142,RH=70,bx=b=>X0+(b-25)*(X1-X0)/28;
for(let b=25;b<53;b+=4){text(''+b,bx(b)+5,117,14,SOFT);T.fillStyle='rgba(235,228,214,.10)';T.fillRect(bx(b),106,1,Y0+RH*6-106)}
const CL=[[[25,41,'ドラム A',{hits:23}],[41,53,'ドラム B',{hits:15}]],[[25,33,'ベース 1',{}],[33,41,'ベース 1',{}],[41,53,'ベース 2',{}]],[[29,41,'カッティング',{mute:1}],[41,53,'リード',{mute:1}]],[[25,41,'ピアノ',{fi:50}],[43,53,'ピアノ 2',{}]],[[27,35,'歌 1番 前半',{fi:16}],[35.5,41,'歌 1番 後半',{fo:20}],[41,52,'歌 サビ',{sel:1}]],[[41,53,'ハモリ',{fi:40}]]];
TR.forEach(([n,m,o],i)=>{const y=Y0+i*RH;fillR('M',40,y+10,10,RH-22,2,rgb(m));fillR('G',39,y+9,12,RH-20,2);text(n,62,y+41,18,o.m?SOFT:INK,'left',700);
 btn('M',146,y+17,32,32,o.m,'copper',17);btn('S',182,y+17,32,32,0,'gold',17);btn('rec',218,y+17,32,32,0,'hot',17);
 CL[i].forEach(([a,b,nm,q],j)=>clip(bx(a)+2,y+4,bx(b)-bx(a)-4,RH-10,nm,i*1.7+j*.9+.6,m,{hd:18,fz:12.5,...q}))});
// 再生位置
{const x=bx(37.25);T.fillStyle='#FFFDF6';T.fillRect(x-1,124,2,Y0+RH*6-128);T.fill(P(`M${x-8} 122h16l-8 13Z`))}
// ミキサー
const D=[[-3,-9],[-6,-14],[-2,-60],[-12,-18],[-4,2.5],[-14,-22]],MY=596;
[...TR,['マスター','silver',{ms:1}]].forEach(([n,m,o],i)=>{const x=40+i*138+(o.ms?22:0);fillR('M',x+2,MY,112,5,2,rgb(m));fillR('G',x+1,MY-1,114,7,2);text(n,x+58,MY+30,17,o.m?SOFT:INK,'center',700);
 if(!o.ms){btn('M',x+4,MY+42,33,30,o.m,'copper',16);btn('S',x+42,MY+42,33,30,0,'gold',16);btn('rec',x+80,MY+42,33,30,0,'hot',16)}else text('出力 1-2',x+58,MY+62,14,SOFT,'center');
 const[d,l]=o.ms?[0,-6.2]:D[i];fader(x+26,MY+100,226,d,m,l,{mute:o.m,fz:11});
 text(o.m?'無音':d.toFixed(1)+' dB',x+58,MY+362,15,o.m?SOFT:INK,'center',700);if(o.over)text('0 dB超過',x+58,MY+384,13.5,'#FF9478','center',700)});
// 選んだトラックの装置
const X=1070;text('ボーカル',X,MY+10,20,INK,'left',700);text('のエフェクト',X+84,MY+10,16,SOFT);
btn('power',X,MY+34,36,32,1,'gold',19);text('コンプレッサー',X+48,MY+57,17,INK,'left',700);
[['スレッショルド',.34,'-24 dB'],['レシオ',.42,'4.0 : 1'],['アタック',.25,'8 ms'],['リリース',.55,'120 ms'],['ゲイン',.8,'+9 dB']].forEach(([n,v,s],i)=>knob(X+44+i*103,MY+150,28,v,'gold',n,s,{fz:13}));
btn('power',X,MY+236,36,32,1,'gold',19);text('EQ',X+48,MY+259,17,INK,'left',700);btn('power',X+350,MY+236,36,32,0,'gold',19);text('リバーブ',X+398,MY+259,17,SOFT,'left',700);
{const y=MY+282,h=100,w=320;fillR('G',X,y,w,h,4);T.fillStyle='rgba(235,228,214,.13)';T.fillRect(X+4,y+h/2,w-8,1);[60,140,220].forEach(q=>T.fillRect(X+q,y+4,1,h-8));
 const f=t=>y+h/2+38*Math.exp(-Math.pow(t/.09,2))*1.05+16*Math.exp(-Math.pow((t-.36)/.1,2))-26*Math.exp(-Math.pow((t-.74)/.16,2));let s='';for(let i=0;i<=80;i++)s+=(i?'L':'M')+(X+5+(w-10)*i/80)+' '+f(i/80);path('M',P(s),rgb('gold'),5);[.36,.74].forEach(t=>{const p=new Path2D;p.arc(X+5+(w-10)*t,f(t),8,0,7);path('C',p,rgb('cap'))})
 ;text('100',X+60,y+h+16,12,SOFT,'center');text('1k',X+140,y+h+16,12,SOFT,'center');text('10k Hz',X+226,y+h+16,12,SOFT,'center')}
knob(X+398,MY+338,24,.3,'gold','残響時間','1.8 秒',{fz:13,off:1});knob(X+476,MY+338,24,.22,'gold','ミックス','22 %',{fz:13,off:1});
render();
