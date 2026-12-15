// Bundled locally with only Habblaud's canvas, simulation and English dictionary.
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
world.setFrameCap(18);

const startedAt=Date.now();
let rev=0, automatic=true, nextFrame=0;
const pending=[], occupied=new Map();
const activityIcon={think:"💭",respond:"✍️",other:"💻",communicate:"💬",ask:"✋",wait:"⌛",done:"✅",run:"⚙️",edit:"✏️",read:"📖"};

function agent(a,prev,now){
  const same=prev?.status===a.status;
  const activity=a.status==="idle" ? undefined :
    prev?.activity?.text===a.label && same ? prev.activity :
    {id: a.id+"-"+rev,at:now,text:a.label,kind:a.kind,icon:activityIcon[a.kind] || "💻"};
  return {id:a.id, name:a.name, kind:a.parent?"sub":"main", parentId:a.parent, roomId:"team",
    look:hash32(a.id)%2?"f":"m", seed:hash32("Tandem-"+a.id), role:a.name,
    account:"Tandem",sessionId:a.id, status:a.status,
    waitingFor:a.status==="waiting"?a.label:undefined,
    startedAt:prev?.startedAt??now, statusSince:same?prev.statusSince:now,
    lastEventAt:prev && activity===prev.activity && same ? prev.lastEventAt : now,
    activity,recent:activity?[activity]:[],tasks:[],
    stats:{toolCalls:0,tokensIn:0,tokensOut:0,subagents:0}};
}

function update(data){
  const now=Date.now();
  const before=new Map(store.snapshot?.agents.map(a=>[a.id,a]));
  rev++;
  const agents=data.agents.map(a=>agent(a,before.get(a.id),now));
  // Show a helper delivering a result once before the simulation removes it.
  for(const old of before.values()) {
    if(old.parentId && old.status!=="done" && !agents.some(a=>a.id===old.id))
      agents.push({...old,status:"done",statusSince:now});
  }
  store.snapshot={rev,serverTime:now,agents,accounts:[],
    rooms:[{id:"team",name:"Tandem",path:"team",seed:42,slot:0,createdAt:startedAt}],
    meta:{demo:false,version:"Tandem",sources:[],startedAt}};
  store.emit();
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
world.onSelect(sel=>{ document.title=sel?.type==="agent"?sel.id.split(".")[0]:""; });
setInterval(()=>{
  const now=Date.now();
  for(let i=0;i<pending.length;){
    const p=pending[i];
    if(now>=p.until || visit(p.from,p.to,now)) pending.splice(i,1);
    else i++;
  }
  frameTeam(now);
},200);

window.tandemOffice = data=>{
  if(data.agents) update(data);
  if(data.view!==undefined){
    automatic=data.view==="team";
    world.select(null);
    if(automatic) nextFrame=0;
    else if(data.view==="overview") world.overview();
    else world.select({type:"agent",id:data.view},{focus:true});
  }
};
