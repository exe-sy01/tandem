// Input and decorations share the existing simulation, camera and frame loop.
import { TILE } from "upstream/client/src/world/constants";
import { visitorInfo } from "upstream/client/src/world/sim/visitor";
import { hash32 } from "upstream/shared/hash";

export function createPlay(world,manual){
  const {sim,camera}=world;
  let layout={rooms:0,looks:[],items:[]}, walking=false, artist=false;
  let serial=0, avatar, meeting=0, sitting=null, arrival=false, drag=null;
  const lampsOff=new Set();
  const canvas=document.querySelector("canvas");
  const ids=["team","meeting","studio","library","workshop"];
  const emit=(action,...args)=>window.tandemEvent(JSON.stringify([++serial,action,...args]));
  const room=id=>meeting & (1<<Number(id)) ? "meeting" : "team";
  function rooms(createdAt){
    return ["Tandem","Planning","Studio","Library","Workshop"].slice(0,2+Math.min(3,layout.rooms))
      .map((name,slot)=>({id:ids[slot],
        name,path:name,seed:42+slot*19,slot,createdAt}));
  }
  function appearance(id){
    const variant=layout.looks[id]||0;
    return {look:(hash32(id)+variant)%2?"f":"m",seed:hash32("Tandem-"+id+(variant?"-"+variant:""))};
  }
  function follow(){
    manual();
    world.markMoved();
    camera.stop();
    world.followVisitor();
  }
  function ready(){
    if(!walking || !sim.rooms.size || (sim.visitor && avatar===layout.avatar)) return;
    const info=visitorInfo({name:"You",look:layout.avatar%2?"f":"m"},Date.now());
    info.seed=hash32("player-"+layout.avatar);
    if(sim.setVisitor(info,Date.now())){
      avatar=layout.avatar;
      arrival=true;
      sitting=null;
    }
  }
  window.officeBefore=()=>{
    if(arrival && sim.visitor){
      arrival=false;
      follow();
      world.zoomBy(2/camera.zoom);
    }
    if(sitting && sim.visitor && !sim.visitorBusy && !sim.visitor.step && !sim.visitor.queue.length){
      const v=sim.visitor;
      if(v.tx===sitting.x && v.ty===sitting.y){
        v.dir=["down","left","up","right"][sitting.rotation];
        v.setPose("sit");
      }
    }
  };
  // Intercept character drags only. All other drags pan the original camera.
  canvas.addEventListener("pointerdown",e=>{
    if(artist || e.button!==0) return;
    const hit=world.pick(e.clientX,e.clientY);
    if(hit?.type!=="agent") return;
    e.stopImmediatePropagation();
    manual();
    camera.stop();
    camera.follow=null;
    canvas.setPointerCapture(e.pointerId);
    drag={id:hit.id,x:e.clientX,y:e.clientY,sx:e.clientX,sy:e.clientY};
  },true);
  canvas.addEventListener("pointermove",e=>{
    if(!drag) return;
    drag.x=e.clientX; drag.y=e.clientY;
  },true);
  canvas.addEventListener("pointerup",e=>{
    if(!drag) return;
    const {id,sx,sy}=drag;
    drag=null;
    if(Math.hypot(sx-e.clientX,sy-e.clientY)<5) return select(id);
    const b=sim.rooms.get("meeting")?.layout.rect;
    if(!b) return;
    const {x,y}=camera.screenToWorld(e.clientX,e.clientY);
    if(x>=b.x*TILE && x<(b.x+b.w)*TILE && y>=b.y*TILE && y<(b.y+b.h)*TILE)
      emit("invite",id.split(".")[0]);
  },true);
  canvas.addEventListener("lostpointercapture",()=>drag=null);
  function select(id,talk=false){
    manual();
    world.select({type:"agent",id},{focus:!talk});
    emit(talk?"talk":"monitor",id.split(".")[0],id);
  }
  function interact(){
    const v=sim.visitor;
    if(!v || sim.visitorBusy) return;
    let nearest, distance=TILE*2.7;
    for(const c of sim.chars.values()){
      if(c.gone || c.inside || c.leaving) continue;
      const d=Math.hypot(c.x-v.x,c.y-v.y);
      if(d<distance){ nearest=c; distance=d; }
    }
    if(nearest) return select(nearest.id,true);
    for(const r of sim.rooms.values()){
      const board=r.layout.spots.find(p=>p.kind==="whiteboard");
      if(board && Math.hypot(board.x-v.x,board.y-v.y)<TILE*2.6) return emit("board");
    }
    emit("hint");
  }
  function input(data){
    if(data.walk!==undefined && data.walk!==walking){
      walking=data.walk;
      if(walking) ready();
      else { sim.setVisitor(null,Date.now()); sitting=false; }
    }
    if(data.artist!==undefined) artist=data.artist;
    if(data.zoom) world.zoomBy(data.zoom);
    if(data.intent && walking){
      sim.visitorIntent=data.intent;
      if(data.intent.dx || data.intent.dy){ sitting=false; follow(); }
    }
    if(data.interact && walking) interact();
  }
  window.officeClick=(hit,at)=>{
    manual();
    const p=camera.screenToWorld(at.x,at.y);
    const x=Math.floor(p.x/TILE), y=Math.floor(p.y/TILE);
    if(artist){
      for(const r of sim.rooms.values()){
        const b=r.layout.rect;
        if(x>b.x && x<b.x+b.w-1 && y>=b.y+2 && y<b.y+b.h-1 && sim.building.grid.get(x,y)===1)
          return emit("place",r.info.slot,x-b.x,y-b.y);
      }
      return emit("floor");
    }
    if(hit?.type==="agent") return select(hit.id);
    for(const item of layout.items){
      const b=sim.rooms.get(ids[item.room])?.layout.rect;
      if(!b || x!==b.x+item.x || y!==b.y+item.y) continue;
      if(item.kind===2){
        const key=x+","+y;
        if(lampsOff.has(key)) lampsOff.delete(key); else lampsOff.add(key);
        return;
      }
      if(item.kind===1 && walking && sim.visitorWalkTo(x,y)){
        sitting={x,y,rotation:item.rotation};
        follow();
        return;
      }
    }
    for(const r of sim.rooms.values()){
      for(const board of r.layout.wallItems){
        if(board.kind==="whiteboard" && Math.abs(p.x-board.cx)<TILE*1.6 && p.y<=board.baseY && p.y>board.baseY-TILE*2) return emit("board");
      }
      for(const f of r.layout.furniture){
        if(f.kind!=="desk" && f.kind!=="desk_back") continue;
        if(x<f.tx || x>=f.tx+2 || y<f.ty-1 || y>f.ty) continue;
        for(const c of sim.chars.values()){
          if(c.homeSpot && sim.spots.get(c.homeSpot)?.deskId===f.id) return select(c.id);
        }
      }
    }
    world.select(null);
    emit("clear");
    if(walking){
      sitting=false;
      const goal=sim.building.grid.nearestWalkable(x,y,2);
      if(goal && sim.visitorWalkTo(goal.x,goal.y)) follow();
    }
  };
  // Room-relative coordinates survive building expansion. Furnishings are
  // decorative so a user can never seal a doorway or strand an agent.
  window.officeDraw=(ctx,dpr)=>{
    if(!layout.items.length && !drag) return;
    ctx.save();
    ctx.setTransform(dpr,0,0,dpr,0,0);
    if(drag){
      const b=sim.rooms.get("meeting")?.layout.rect;
      if(b){
        const start=camera.worldToScreen(b.x*TILE,b.y*TILE);
        ctx.strokeStyle="#79e4c8";ctx.lineWidth=3;
        ctx.strokeRect(start.x,start.y,b.w*TILE*camera.zoom,b.h*TILE*camera.zoom);
        ctx.fillStyle="#102a30";ctx.fillRect(drag.x+8,drag.y-24,120,22);
        ctx.fillStyle="#b8ffec";ctx.font="bold 12px sans-serif";ctx.fillText("Drop in Planning",drag.x+16,drag.y-9);
      }
    }
    for(const item of layout.items){
      const r=sim.rooms.get(ids[item.room]);
      if(!r || !r.present) continue;
      const {x,y}=camera.worldToScreen((r.layout.rect.x+item.x+.5)*TILE,(r.layout.rect.y+item.y+.5)*TILE);
      const z=camera.zoom;
      if(x < -18*z || y < -10*z || x>camera.viewW+18*z || y>camera.viewH+24*z) continue;
      ctx.save();
      ctx.translate(Math.round(x),Math.round(y));
      ctx.scale(z,z);
      const box=(color,x,y,w,h)=>{ctx.fillStyle=color;ctx.fillRect(x,y,w,h)};
      box("#21192e55",-7,-2,14,6);
      if(item.kind===3) ctx.rotate(item.rotation*Math.PI/2);
      else {
        if(item.rotation===1 || item.rotation===2) ctx.scale(-1,1);
        if(item.rotation>=2) ctx.translate(1,-1);
      }
      if(item.kind===0){
        box("#783f38",-4,-6,8,9); box("#dc8056",-3,-5,6,7);
        box("#285846",-6,-10,11,6); box("#4da166",-3,-14,4,9);
        box("#8bcb70",-6,-11,5,3);box("#72ba67",2,-13,4,6);
      }else if(item.kind===1){
        box("#352c45",-6,-5,12,8);box("#b76048",-5,-6,10,7);
        box("#e49a61",-5,-9,10,5);box("#ffe097",-4,-8,8,2);
        box("#834237",-5,0,2,4);box("#834237",3,0,2,4);
      }else if(item.kind===2){
        box("#514165",-4,0,8,3);box("#443551",-1,-14,2,15);
        box("#e6a849",-5,-17,10,7);box(lampsOff.has((r.layout.rect.x+item.x)+","+(r.layout.rect.y+item.y))?"#906647":"#ffdf84",-6,-13,12,4);
        box("#fff2bd",1,-16,3,5);
      }else if(item.kind===4){
        box("#734433",-5,-17,2,20);box("#734433",3,-17,2,20);
        box("#dc9857",-7,-18,14,14);box("#a5d7f0",-6,-17,12,11);
        box("#ffdd7a",1,-16,3,3);box("#508965",-6,-10,12,4);box("#487859",-5,-12,5,4);
      }else if(item.kind===5){
        box("#6e412d",-7,-17,14,20);box("#cf9252",-7,-17,14,2);
        for(let row=0;row<2;row++){
          const top=-14+row*8;
          box("#daa96d",-6,top+6,12,1);
          for(let col=0;col<5;col++) box(["#d2785b","#6bad91","#f8d27b","#6c91be","#c16a78"][(col+row*2)%5],-5+col*2,top+(col%2),2,6-col%2);
        }
      }else if(item.kind===6){
        box("#302842",-7,-19,14,22);box("#cf578d",-6,-18,12,3);
        box("#162e43",-5,-14,10,8);box("#65dccb",-4,-12,6,2);box("#fbde87",2,-9,2,2);
        box("#7966ad",-7,-5,14,3);box("#f08b70",2,-5,2,2);box("#5acfc1",-4,-5,2,2);
      }else{
        box("#513855",-8,-5,16,10);box("#c36976",-7,-4,14,8);
        box("#f5bc89",-5,-2,10,4);box("#875171",-3,-1,6,2);
      }
      ctx.restore();
    }
    ctx.restore();
  };
  return {input,follow,ready,rooms,room,appearance,configure(next){if(sitting && !next.items.some(item=>item.kind===1 && item.x+sim.rooms.get(ids[item.room])?.layout.rect.x===sitting.x && item.y+sim.rooms.get(ids[item.room])?.layout.rect.y===sitting.y)) sitting=null;layout=next; meeting=next.meeting||0;}};
}
