// Bundled locally with only Habblaud's canvas, simulation and English dictionary.
import { createPlay } from "./play";
import { createWorld } from "upstream/client/src/world";
import { facing } from "upstream/client/src/world/sim/character";
import { hash32 } from "upstream/shared/hash";
import { registerDictionary, setLocale } from "upstream/shared/i18n";
import { EN } from "upstream/shared/locales/en";

registerDictionary("en", EN);
setLocale("en");
const canvas = document.createElement("canvas");
document.body.style.cssText = "margin:0;overflow:hidden;background:#14151b";
canvas.style.cssText = "display:block;width:100vw;height:100vh;touch-action:none";
document.body.replaceChildren(canvas);
const store = {
  snapshot:null,
  on(_,cb){ this.emit=cb; return ()=>{}; }
};
const world = createWorld(canvas,store);
const {sim,camera} = world;
world.setOptions({theme:"none",dayNight:true,liveliness:"lively",bubbles:"important",
  carArrivals:false,followSelected:true,showNames:true});
// The host renews this while painting. Minimized windows can stop receiving
// UI callbacks entirely, so suspend locally even if no hide event arrives.
// Tandem owns focus, so do not apply Chromium's second, headless focus
// throttle. Keep click-to-walk smooth for the entire path, even after the
// native input boost expires.
window.officeCap=(budget,cameraMoving)=>{
  if(budget<=4 || budget===60) return budget;
  const v=sim.visitor;
  if(cameraMoving || (v && (v.step || v.queue.length || sim.visitorIntent.dx || sim.visitorIntent.dy))) return 60;
  // Leads and helpers share the same simulation. Stop at the first visible
  // walker. Include a sprite margin so movement is smooth at the screen edge.
  const halfW=camera.viewW/(2*camera.zoom)+16;
  const halfH=camera.viewH/(2*camera.zoom)+36;
  for(const c of sim.chars.values()){
    if(c.gone || c.inside || c.alpha<=0) continue;
    if(c.pose!=="walk" && c.pose!=="run" && c.step?.t!=="go") continue;
    if(Math.abs(c.x-camera.x)<=halfW && Math.abs(c.y-camera.y)<=halfH) return 60;
  }
  return budget;
};
world.setFrameCap(5);
let sleepTimer, tickTimer;
function pace(fps){
  clearTimeout(sleepTimer);
  if(!fps){
    sim.visitorIntent={dx:0,dy:0,run:false};
    clearInterval(tickTimer);
    tickTimer=undefined;
    world.setSuspended(true);
    return;
  }
  world.setFrameCap(fps);
  world.setSuspended(false);
  tickTimer ??= setInterval(tick,200);
  sleepTimer=setTimeout(()=>pace(0),2500);
}

const startedAt=Date.now();
let rev=0, automatic=true, nextFrame=0;
const play=createPlay(world,()=>{automatic=false;});
const pending=[], occupied=new Map();
const activityIcon={think:"💭",respond:"✍️",other:"💻",communicate:"💬",ask:"✋",wait:"⌛",done:"✅",run:"⚙️",edit:"✏️",read:"📖"};

function agent(a,prev,now){
  const same=prev?.status===a.status;
  const activity=a.status==="idle" ? undefined :
    prev?.activity?.text===a.label && same ? prev.activity :
    {id: a.id+"-"+rev,at:now,text:a.label,kind:a.kind,icon:activityIcon[a.kind] || "💻"};
  return {id:a.id, name:a.name, kind:a.parent?"sub":"main", parentId:a.parent, roomId:play.room(a.parent??a.id),
    ...play.appearance(a.id), role:a.name,
    account:"Tandem",sessionId:a.id, status:a.status,
    waitingFor:a.status==="waiting"?a.label:undefined,
    startedAt:prev?.startedAt??now, statusSince:same?prev.statusSince:now,
    lastEventAt:prev && activity===prev.activity && same ? prev.lastEventAt : now,
    title:a.parent && a.label!=="Helping"?a.label:undefined,
    activity,recent:activity?[activity]:[],tasks:[],
    stats:{toolCalls:0,tokensIn:0,tokensOut:0,subagents:0}};
}

function update(data){
  const now=Date.now();
  const before=new Map(store.snapshot?.agents.map(a=>[a.id,a]));
  rev++;
  const agents=data.agents.map(a=>agent(a,before.get(a.id),now));
  // Show a helper delivering a result once before the simulation removes it.
  const live=new Set(agents.map(a=>a.id));
  for(const old of before.values()) {
    if(old.parentId && old.status!=="done" && !live.has(old.id))
      agents.push({...old,status:"done",statusSince:now});
  }
  store.snapshot={rev,serverTime:now,agents,accounts:[],
    rooms:play.rooms(startedAt),
    meta:{demo:false,version:"Tandem",sources:[],startedAt}};
  store.emit();
  play.ready();
  for(const [from,to] of data.visits) {
    if(from!==to && !pending.some(p=>p.from===from && p.to===to))
      pending.push({from,to,until:now+18000});
  }
  if(pending.length>48) pending.splice(0,pending.length-48);
}

// Main agents are colleagues, never reparented as subagents. Borrow the same
// path and seat handling that Habblaud uses for a delivery, then resume work.
function visit(from,to,now){
  const a=sim.chars.get(from), b=sim.chars.get(to);
  if(!a || !b || a.leaving || b.leaving || a.gone || b.gone) return false;
  if([a,b].some(c=>c.arriving || c.mode==="wait" || occupied.get(c.id)>now ||
    (c.step && !sim.interruptible(c.step)))) return false;
  const goal=sim.besideTile(b,a);
  sim.interrupt(a);
  sim.interrupt(b);
  const steps=[];
  sim.pushLeave(a,steps);
  const limit=now+9500;
  occupied.set(from,limit);
  occupied.set(to,limit);
  // Keep the recipient in place until the messenger gets there. An approval
  // or a status change can still interrupt the visit immediately.
  b.queue.push({t:"until",cond:()=>occupied.get(to)<=Date.now(),minMs:0,maxMs:9500,dir:b.dir});
  steps.push({t:"go",tx:goal.x,ty:goal.y,held:"papers",run:true},
    {t:"do",fn:()=>{
      if(a.gone || b.gone || Math.hypot(a.x-b.x,a.y-b.y)>56) return;
      a.dir=facing(a.x,a.y,b.x,b.y);
      b.dir=facing(b.x,b.y,a.x,a.y);
      a.showBubble("💬","To "+b.info.name,2400,sim.now);
      b.setIcon("check",1900,sim.now);
      occupied.set(from,sim.now+2450);
      occupied.set(to,sim.now+2450);
    }},
    {t:"act",pose:"talk",held:"papers",ms:2400});
  a.queue.push(...steps);
  return true;
}

function frameTeam(now){
  if(!automatic || now<nextFrame) return;
  const people=Array.from(sim.chars.values()).filter(c=>!c.gone);
  if(!people.length) return;
  nextFrame=now+850;
  const xs=people.map(c=>c.x), ys=people.map(c=>c.y);
  const x=Math.min(...xs), y=Math.min(...ys), w=Math.max(...xs)-x, h=Math.max(...ys)-y;
  const z=Math.max(camera.minZoom, Math.min(3,camera.viewW/(w+142),camera.viewH/(h+115)));
  const cx=x+w/2, cy=y+h/2-20;
  if(Math.abs(cx-camera.x)>12 || Math.abs(cy-camera.y)>12 || Math.abs(camera.zoom-z)>0.18){
    world.markMoved();
    camera.follow=null;
    camera.animateTo(cx,cy,z,now,650);
  }
}
canvas.addEventListener("pointerdown",()=>automatic=false);
canvas.addEventListener("wheel",()=>automatic=false);

// One helper at a time takes a short walk to a whiteboard. No synthetic
// task, transcript entry or model work. A real completion interrupts the walk.
let nextWalk=0;
function helperWalk(now){
  if(now<nextWalk || pending.length) return;
  nextWalk=now+3500;
  for(const c of sim.chars.values()){
    if(!c.info.parentId || c.mode!=="work" || !c.seated || c.arriving || c.leaving || c.gone ||
      (c.step && !sim.interruptible(c.step)) || now<c.info.startedAt+8000 || now<c.tandemNextWalk) continue;
    const board=sim.rooms.get(c.roomId)?.layout.spots.find(p=>p.kind==="whiteboard");
    if(!board) continue;
    c.tandemNextWalk=now+40000+(c.info.seed%19000);
    nextWalk=now+9500;
    sim.interrupt(c);
    const steps=[];
    sim.pushLeave(c,steps);
    steps.push({t:"go",tx:board.tx,ty:board.ty,held:"papers"},
      {t:"act",pose:"stand",held:"papers",ms:1650});
    c.queue.push(...steps);
    break;
  }
}

function tick(){
  const now=Date.now();
  for(let i=0;i<pending.length;){
    const p=pending[i];
    if(now>=p.until || visit(p.from,p.to,now)) pending.splice(i,1);
    else i++;
  }
  helperWalk(now);
  frameTeam(now);
}
pace(5);

window.tandemOffice = data=>{
  if(data.fps!==undefined) pace(data.fps);
  if(data.layout) play.configure(data.layout);
  if(data.agents) update(data);
  play.input(data);
  if(data.view!==undefined){
    automatic=data.view==="team";
    world.select(null);
    if(automatic) nextFrame=0;
    else if(data.view==="me") play.follow();
    else if(data.view==="meeting") world.focusRoom("meeting");
    else if(data.view==="overview") world.overview();
    else world.select({type:"agent",id:data.view},{focus:true});
  }
};
