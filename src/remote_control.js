"use strict";
// Settings and chat tools for the phone. Loaded after the page's own script, which it extends.

const chevron='<svg class="go" width="16" height="16" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 5l7 7-7 7"/></svg>';
const dots='<svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true" fill="currentColor"><circle cx="5" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><circle cx="19" cy="12" r="1.9"/></svg>';
const tune=glyph("M4 7h9m5 0h2M4 17h2m5 0h9M13 7a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M6 17a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0");

// ---- building blocks ----
// Each drawn control registers what it does; one listener per container runs it.
let reg=[];
const pageActs=[],sheetActs=[];
const on=f=>{reg.push(f);return ' data-h="'+(reg.length-1)+'"'};
const attr=esc;
const section=(t,hint)=>'<h2 class="sect">'+esc(t)+"</h2>"+(hint?'<p class="hint">'+esc(hint)+"</p>":"");
const note=t=>'<p class="hint">'+esc(t)+"</p>";
const row=(label,value,f,hint,cls="")=>'<button class="set '+cls+'"'+on(f)+'><span class="l">'+esc(label)+(hint?"<small>"+esc(hint)+"</small>":"")+'</span>'+(value?'<span class="v">'+esc(value)+"</span>":"")+chevron+"</button>";
const toggle=(label,value,f,hint)=>'<button class="set" role="switch" aria-checked="'+!!value+'"'+on(()=>f(!value))+'><span class="l">'+esc(label)+(hint?"<small>"+esc(hint)+"</small>":"")+'</span><i class="sw"></i></button>';
const stepper=(label,value,low,high,f,hint)=>'<div class="set"><span class="l">'+esc(label)+(hint?"<small>"+esc(hint)+"</small>":"")+'</span><span class="step"><button aria-label="'+attr(label)+' less"'+(value<=low?" disabled":"")+on(()=>f(value-1))+'>−</button><b>'+value+'</b><button aria-label="'+attr(label)+' more"'+(value>=high?" disabled":"")+on(()=>f(value+1))+">+</button></span></div>";
const action=(label,f,cls="")=>'<button class="act '+cls+'"'+on(f)+">"+esc(label)+"</button>";
const field=(label,value,f,o={})=>'<label class="field"><span>'+esc(label)+"</span>"+(o.area
  ?'<textarea rows="'+(o.rows||3)+'" placeholder="'+attr(o.ph||"")+'"'+(o.max?' maxlength="'+o.max+'"':"")+on(f)+">"+esc(value)+"</textarea>"
  :'<input placeholder="'+attr(o.ph||"")+'"'+(o.numeric?' inputmode="numeric"':"")+(o.max?' maxlength="'+o.max+'"':"")+' value="'+attr(value)+'"'+on(f)+">")+(o.hint?"<small>"+esc(o.hint)+"</small>":"")+"</label>";
const radio=(items,now,f)=>items.map(o=>'<button class="set pickrow" role="radio" aria-checked="'+(o.id===now)+'"'+on(()=>f(o))+'><span class="l">'+esc(o.label)+(o.hint?"<small>"+esc(o.hint)+"</small>":"")+'</span><i class="tick">'+(o.id===now?"✓":"")+"</i></button>").join("");
const chips=(items,now,f)=>'<div class="chips">'+items.map(o=>'<button aria-pressed="'+(o.id===now)+'"'+on(()=>f(o.id))+">"+esc(o.label)+"</button>").join("")+"</div>";

function wire(el,acts){
  const run=(e,typed)=>{
    const b=e.target.closest("[data-h]");
    if(!b||!el.contains(b)||b.disabled||/^(INPUT|TEXTAREA)$/.test(b.tagName)!==typed)return;
    const f=acts[+b.dataset.h];
    if(f)typed?f(b.value,b):f(b);
  };
  el.addEventListener("click",e=>run(e,false));
  el.addEventListener("change",e=>run(e,true));
}
wire($("pbody"),pageActs);wire($("sheetin"),sheetActs);

function sheet(title,build){
  sheetActs.length=0;reg=sheetActs;
  const h="<h3>"+esc(title)+"</h3>"+build();
  $("sheetin").innerHTML=h;openSheet();$("sheetin").scrollTop=0;
}
const closeSheet=()=>$("sheet").close();
const choose=(title,items,now,f,hint)=>sheet(title,()=>(hint?note(hint):"")+radio(items,now,o=>{closeSheet();if(o.id!==now)f(o.id,o)}));
const confirmSheet=(title,text,label,f,cls="danger")=>sheet(title,()=>note(text)+'<div class="acts">'+action(label,()=>{closeSheet();f()},cls)+action("Cancel",closeSheet)+"</div>");
function askSheet(title,o,f){
  sheet(title,()=>(o.hint?note(o.hint):"")+field(o.label,o.value||"",()=>{},{area:o.area,rows:o.rows||4,max:o.max,ph:o.ph})+'<div class="acts">'+action(o.button||"Save",()=>{
    const v=$("sheetin").querySelector(".field input,.field textarea").value.trim();
    if(!v)return toast("Write something first");
    closeSheet();f(v);
  },"primary")+"</div>");
  $("sheetin").querySelector(".field input,.field textarea").focus();
}

// Changes are sent one at a time, in the order they were made.
let line=Promise.resolve();
function change(path,body,o={}){
  const go=async()=>{
    let r=null;
    try{r=await api(path,body);if(r.note||o.done)toast(r.note||o.done)}
    catch(e){if(e.message==="pair")return null;toast(e.message)}
    if(page&&!o.quiet)await refreshPage();
    kick();
    return r;
  };
  return line=line.then(go,go);
}
const quietly=(path,body)=>change(path,body,{quiet:true,done:"Saved"});

// ---- pages ----
let chatView=null;
const depth=()=>history.state?.d||0;
function openPage(name,args={}){
  closeSheet();
  if(!page&&cur){const b=$("tscroll");chatView={top:b.scrollTop,end:!scrolledUp}}
  if(page)page.top=$("pbody").scrollTop;
  if(page)history.replaceState({...history.state,top:page.top},"");
  history.pushState({d:depth()+1,c:cur,p:{name,args}},"");
  showPage({name,args});
}
function showPage(p,top=0){
  page={name:p.name,args:p.args,q:"",data:null,top};
  $("ptitle").textContent=pages[p.name].title(p.args);
  $("pbody").innerHTML='<div class="empty">Loading…</div>';
  show("page");
  refreshPage();
}
async function refreshPage(){
  const mine=page;if(!mine)return;
  try{
    const d=await pages[mine.name].load(mine.args);
    if(page!==mine)return;
    const first=!mine.data;mine.data=d;drawPage();
    if(first)$("pbody").scrollTop=mine.top;
  }catch(e){
    if(page!==mine||e.message==="pair")return;
    if(mine.data)return toast(e.message);
    pageActs.length=0;reg=pageActs;
    $("pbody").innerHTML='<div class="empty">'+esc(e.message)+'</div><div class="acts">'+action("Try again",()=>showPage(mine))+"</div>";
  }
}
function drawPage(){
  const body=$("pbody"),top=body.scrollTop,at=body.contains(document.activeElement)?document.activeElement.dataset.h:null;
  pageActs.length=0;reg=pageActs;
  const p=pages[page.name];
  $("ptitle").textContent=p.title(page.args,page.data);
  body.innerHTML='<div class="pagein">'+p.draw(page.data,page.args)+"</div>";
  p.after?.(page.data,page.args);
  body.scrollTop=top;
  if(at!=null)body.querySelector('[data-h="'+at+'"]')?.focus({preventScroll:true});
}
/** A search box over a long list. Only the list is drawn again while typing. */
function searchable(ph,items,match,draw,extra){
  const base=reg.length;
  page.list=()=>{
    pageActs.length=base+1;reg=pageActs;
    const q=page.q.trim().toLowerCase(),hits=items.filter(x=>!q||match(x).toLowerCase().includes(q)),shown=hits.slice(0,120);
    return (extra?.(page.q.trim(),hits)||"")+(shown.map(draw).join("")||'<div class="empty">Nothing found</div>')+(hits.length>shown.length?note((hits.length-shown.length)+" more. Type to narrow the list."):"");
  };
  on(()=>{});
  return '<div class="find"><input type="search" id="pfind" aria-label="'+attr(ph)+'" placeholder="'+attr(ph)+'" value="'+attr(page.q)+'"></div><div id="plist">'+page.list()+"</div>";
}
$("pbody").addEventListener("input",e=>{if(e.target.id==="pfind"&&page?.list){page.q=e.target.value;$("plist").innerHTML=page.list()}});
$("pback").innerHTML=$("back").innerHTML;
$("pback").onclick=()=>history.back();
$("options").innerHTML=dots;$("options").onclick=()=>openPage("chat",{chat:cur});
$("prefs").innerHTML=tune;$("prefs").onclick=()=>openPage("settings");

/** Open a chat in place of the page that led to it. */
function swapTo(id){history.replaceState({d:depth(),c:id},"");openChat(id,false)}
/** Return to the chat list, dropping the pages above it. */
function leave(){const d=depth();if(d)history.go(-d);else if(cur)closeChat()}

window.onpopstate=e=>{
  if(document.activeElement!==document.body)document.activeElement?.blur?.();
  closeSheet();$("viewer").close();
  const s=e.state||{};
  if(s.p){
    if((s.c||null)!==cur){if(s.c)openChat(s.c,false);else{cur=null;kick()}}
    return showPage(s.p,s.top||0);
  }
  if(!s.c){if(cur)closeChat();else{show("list");if(data)renderList()}return}
  if(s.c!==cur||!page)return openChat(s.c,false);
  show("chat");
  if(chatView){if(chatView.end)lastLen=0;else $("tscroll").scrollTop=chatView.top}
  chatView=null;render();fitInput();
};

const q=o=>"?"+new URLSearchParams(o);
const riskText=(a,o)=>o.hint+". "+a+" can then act without asking you. Choose this only for work you trust.";
function chooseAccess(a,o,f){if(o.risky)confirmSheet("Give "+a+" “"+o.label+"”?",riskText(a,o),"Use "+o.label,f);else f()}

const pages={
  // ---- one agent ----
  agent:{
    title:a=>a.agent,
    load:a=>api("/api/agent"+q(a)),
    draw(d,a){
      const set=(field,value)=>change("/api/agent/set",{...a,field,value});
      let h="";
      if(a.chat){
        const c=d.context||[],pct=c[1]?Math.min(100,Math.round(c[0]*100/c[1])):0;
        if(c[1])h+='<div class="meter" role="img" aria-label="'+pct+'% of context used"><i style="width:'+pct+'%"></i></div>'+note(pct+"% of its context used");
        if(d.busy)h+='<div class="acts">'+action("Stop "+a.agent,()=>change("/api/chat/do",{chat:a.chat,do:"stop_agent",agent:a.agent}),"danger")+"</div>";
      }
      h+=section("Model")+row(d.model,"",()=>openPage("models",a),d.modelId&&d.modelId!==d.model?d.modelId:"");
      if(d.efforts.length||d.effort)h+=section("Effort","Higher thinks longer and uses more of your limit.")+chips([{id:"",label:"Default"},...d.efforts.map(x=>({id:x,label:x}))],d.effort,v=>set("effort",v));
      h+=section("Access",a.chat&&d.access&&!d.perms.some(p=>p.label===d.access)?"Right now: "+d.access:"")+radio(d.perms,d.perm,o=>{if(o.id!==d.perm)chooseAccess(a.agent,o,()=>set("perm",o.id))});
      if(!a.chat)return h;
      h+=section("Skills")+radio([
        {id:"auto",label:"Automatic",hint:"Load project skills for each task and search for more when needed"},
        {id:"provider",label:"Provider defaults",hint:"Use its normal skills and Tandem's suggestions"},
        {id:"off",label:"Off",hint:"Block Tandem skills for this agent"}],d.skills,o=>set("skills",o.id));
      if(d.active.length)h+=note("Active now. Tap one to remove it.")+'<div class="chips">'+d.active.map(n=>'<button'+on(()=>set("drop_skill",n))+">"+esc(n)+" ×</button>").join("")+"</div>";
      h+=section("Specialist")+field("What this agent focuses on here",d.specialist,v=>quietly("/api/agent/set",{...a,field:"specialist",value:v}),{area:true,max:1200,ph:"Example: Review changes for regressions and run focused tests."});
      if(d.canAdapt)h+=toggle("Adjust effort to the task",d.adaptive,v=>set("adaptive",v));
      if(d.budget!=null)h+=field("Context budget in tokens",String(d.budget),v=>quietly("/api/agent/set",{...a,field:"budget",value:/^\d+$/.test(v.trim())?+v:null}),{numeric:true,hint:"0 uses 16,384 tokens. Match your provider's limit."});
      return h;
    }
  },
  models:{
    title:a=>a.agent+" model",
    load:a=>api("/api/models"+q(a)),
    draw(d,a){
      const pick=async id=>{const r=await change("/api/agent/set",{...a,field:"model",value:id},{quiet:true});if(r&&page?.name==="models")history.back()};
      const items=[{id:"",label:"Default",hint:d.default},...d.models.map(m=>({id:m.id,label:m.name,hint:[m.id,m.hint].filter(Boolean).join(" · ")})),...d.added.map(m=>({id:m,label:m,hint:"Added by you"}))];
      return searchable(d.typed?"Search, or type a model ID":"Search models",items,o=>o.label+" "+o.hint,o=>radio([o],d.now,()=>o.id===d.now?history.back():pick(o.id)),
        (typed,hits)=>(!d.models.length?note(d.empty):"")+(d.typed&&typed&&!/\s/.test(typed)&&!items.some(o=>o.id===typed)?row("Use “"+typed+"”","",()=>pick(typed),"As an exact model ID"):""));
    }
  },
  // ---- one chat ----
  chat:{
    title:()=>"Chat options",
    load:a=>api("/api/chat"+q(a)),
    draw(d,a){
      const set=(field,value,more)=>change("/api/chat/set",{chat:a.chat,field,value,...more});
      const act=(what,more)=>change("/api/chat/do",{chat:a.chat,do:what,...more});
      const c=data?.chat?.id===a.chat?data.chat:null;
      const flow=d.flows.find(f=>f.id===d.flow),modes={talk:"Talk",code:"Code",game:"Game development"};
      let h='<p class="lead">'+esc(d.title)+"<small>"+esc(d.place)+"</small></p>";
      h+=section("Agents")+d.team.map(n=>{const x=c?.agents.find(y=>y.name===n);
        return row(n,x?.on?"In use":"",()=>openPage("agent",{chat:a.chat,agent:n}),x?[x.model,x.effort,x.access].filter(Boolean).join(" · "):"")}).join("");
      h+=section("How they work")+row("Team replies",flow.label,()=>choose("Team replies",d.flows,d.flow,v=>set("flow",v)),flow.hint);
      if(d.flow!=="Parallel"){
        const lead={Discuss:"Speaks first",Plan:"Combines the plan",Merge:"Combines the answers",Fix:"Works"}[d.flow]||"Builds";
        h+=row(lead,d.lead,()=>choose(lead,d.leads.map(n=>({id:n,label:n})),d.lead,v=>set("lead",v)));
        if(d.flow!=="Plan"&&d.flow!=="Merge")h+=stepper(d.flow==="Fix"?"Cycles at most":"Rounds at most",d.rounds,1,12,v=>set("rounds",v));
      }
      h+=row("Mode",modes[d.mode],()=>choose("Mode",[
        {id:"talk",label:"Talk",hint:"Discuss without changing files"},{id:"code",label:"Code",hint:"Work in the project"},
        {id:"game",label:"Game development",hint:"Parallel helpers, references, docs and assets"}],d.mode,v=>{
          if(v!=="talk"&&d.needsFolder)openPage("folder",{chat:a.chat,mode:v});else set("mode",v)}));
      if(d.team.length>1&&d.mode!=="talk")h+=toggle("Separate copies",d.separate,v=>set("separate",v),"Each agent works in its own Git copy. Keep the changes you prefer.");
      for(const k of d.copies)h+='<div class="box"><b>'+esc(k.agent)+"'s copy</b><small>"+(k.files==null?"Checking…":k.files?k.files+(k.files===1?" file":" files")+" changed":"Nothing new")+'</small><div class="acts">'
        +(k.files?action("Review",()=>openPage("changes",{chat:a.chat}))+action("Keep this version",()=>act("keep_copy",{agent:k.agent}),"primary"):"")
        +action("Discard",()=>confirmSheet("Discard "+k.agent+"'s copy?","Its folder and what it changed there are deleted. Your own folder is not touched. This can't be undone.","Discard",()=>act("discard_copy",{agent:k.agent})),"danger")+"</div></div>";
      h+=section("Tools");
      if(d.project)h+=row("File changes","",()=>openPage("changes",{chat:a.chat}),"What the agents changed, with undo");
      if(d.project)h+=row("Project sessions",c?.linked?.length?String(c.linked.length):"",showSessions,"Start or open a linked chat in this project");
      h+=row("Save states","",()=>openPage("saves",{chat:a.chat}),"Name this point and return to it as a new chat");
      h+=row("Pinned messages",d.pins.length?String(d.pins.length):"",()=>openPage("pins",{chat:a.chat}),"Given to the agents with every message");
      h+=row("Scheduled prompts",d.schedules.length?String(d.schedules.length):"",()=>openPage("schedules",{chat:a.chat}),"Run while Tandem is open");
      if(d.project)h+=row("Project notes","",()=>openPage("notes",{chat:a.chat}),"Shared by every chat in this project");
      if(d.others.length)h+=row("Hand off to another chat","",()=>openPage("handoff",{chat:a.chat}));
      h+=section("Automatic help")
        +toggle("Choose the agent for me",d.routing,v=>set("routing",v),"For group Chat messages and unassigned plan tasks")
        +toggle("Retry a dropped connection once",d.recovery,v=>set("recovery",v))
        +row("When a usage limit is reached",d.fallback||"Stop",()=>choose("When a usage limit is reached",[{id:"",label:"Stop"},...d.team.map(n=>({id:n,label:"Ask "+n}))],d.fallback||"",v=>set("fallback",v),"The other agent gets the prompt and its usual chat context and permissions."));
      if(d.mode!=="talk")h+=toggle("Include matching project notes",d.recall,v=>set("recall",v),"Sent to each model you use in this chat")
        +toggle("Include matching code",d.retrieve,v=>set("retrieve",v),"Excerpts from indexed folders, sent to each model you use");
      h+=section("This chat")
        +row("Rename","",()=>askSheet("Rename chat",{label:"Name",value:d.title,max:80},v=>set("title",v)))
        +toggle("Pin to the top",d.pinned,v=>set("pinned",v))
        +toggle("Archived",d.archived,v=>set("archived",v),"Hidden from the list. Find it under Archived chats.")
        +row("Duplicate this chat","",async()=>{const r=await act("fork");if(r?.id)swapTo(r.id)},"A new chat with the same messages")
        +row("Save as Markdown","",()=>download(a.chat))
        +row("Delete chat","",()=>confirmSheet("Delete “"+d.title+"”?","The chat is removed from Tandem for good, on your PC too. Files the agents changed stay as they are.","Delete",async()=>{const r=await change("/api/chat/do",{chat:a.chat,do:"delete"},{quiet:true});if(r)leave()}),"","bad");
      return h;
    },
    after(d){
      // Copies are compared in the background on the PC.
      const mine=page;
      if(d.copies.some(k=>k.files==null)&&(mine.waits=(mine.waits||0)+1)<8)setTimeout(()=>{if(page===mine&&!$("sheet").open)refreshPage()},1500);
    }
  },
  changes:{
    title:()=>"File changes",
    load:a=>api("/api/changes"+q(a)),
    draw(d,a){
      const act=(what,more)=>change("/api/chat/do",{chat:a.chat,do:what,...more});
      const file=(f,back)=>'<details class="file"><summary><span class="path">'+esc(f.path)+'</span><span class="add">+'+f.add+'</span><span class="del">−'+f.del+"</span></summary>"
        +f.parts.map(p=>"<small>"+esc(p.agent)+"</small>"+diff(p.diff)).join("")
        +(back&&f.revert?'<div class="acts">'+action("Revert this file",()=>confirmSheet("Revert "+f.path+"?","It goes back to how it was before this chat first changed it.","Revert",()=>act("revert",{path:f.path})),"danger")+"</div>":"")+"</details>";
      const undos=(data?.chat?.id===a.chat&&data.chat.undos)||[];
      let h="";
      for(const c of d.copies)h+=section(c.agent+"'s copy",c.count?"Not in your folder until you keep it.":"Nothing new.")+c.files.map(f=>file(f,false)).join("")
        +(c.count?'<div class="acts">'+action("Keep this version",()=>act("keep_copy",{agent:c.agent}),"primary")+"</div>":"");
      if(undos.length)h+=section("Undo a turn")+undos.slice(0,12).map(u=>row(u.agent,u.count+(u.count===1?" file":" files"),()=>undoTurn(a.chat,u),u.files.slice(0,3).join(", ")+(u.count>3?" and more":""))).join("");
      h+=section("Changed in this chat")+(d.files.map(f=>file(f,true)).join("")||'<div class="empty">No file changes yet</div>')+(d.more?note("Showing the first "+d.files.length+" files. See the rest on your PC."):"");
      return h;
    }
  },
  saves:{
    title:()=>"Save states",
    load:a=>api("/api/saves"+q(a)),
    draw(d,a){
      const act=(what,more)=>change("/api/chat/do",{chat:a.chat,do:what,...more});
      return note("Open a saved conversation as a new chat. Files stay as they are. Deleting this chat also deletes its saves.")
        +'<div class="acts">'+action("Save this point",()=>askSheet("Save this point",{label:"Name",max:80},v=>act("save",{name:v})),"primary")+"</div>"
        +(d.saves.map(s=>'<div class="box"><b>'+esc(s.name)+"</b><small>"+esc(ago(s.ts))+'</small><div class="acts">'
          +action("Open as new chat",async()=>{const r=await act("open_save",{key:s.key});if(r?.id)swapTo(r.id)})
          +action("Delete",()=>confirmSheet("Delete “"+s.name+"”?","This saved point is removed for good.","Delete save",()=>act("delete_save",{key:s.key})),"danger")+"</div></div>").join("")||'<div class="empty">No saves yet</div>');
    }
  },
  pins:{
    title:()=>"Pinned messages",
    load:a=>api("/api/chat"+q(a)),
    draw:(d,a)=>note("The agents are given these with every message.")+(d.pins.map(p=>'<div class="box"><b>'+esc(p.who)+'</b><div class="body">'+md(p.text)+'</div><div class="acts">'+action("Unpin",()=>change("/api/chat/do",{chat:a.chat,do:"unpin",item:p.id}))+"</div></div>").join("")||'<div class="empty">Pin a message from its ⋯ menu</div>')
  },
  schedules:{
    title:()=>"Scheduled prompts",
    load:a=>api("/api/chat"+q(a)),
    draw(d,a){
      const f=page.form||(page.form={agent:data?.chat?.agents.find(x=>x.on)?.name||d.team[0],text:"",delay:"30",repeat:"0"});
      const every=m=>!m?"once":"every "+(m%1440===0?m/1440+(m===1440?" day":" days"):m%60===0?m/60+(m===60?" hour":" hours"):m+" min");
      return note("Prompts run while Tandem is open on your PC, with the agent's normal permissions and charges. A changed model or permission cancels them.")
        +section("New")+row("Agent",f.agent||"None",()=>choose("Agent",d.team.map(n=>({id:n,label:n})),f.agent,v=>{f.agent=v;drawPage()}))
        +field("Prompt",f.text,v=>{f.text=v},{area:true})+field("Start in how many minutes",f.delay,v=>{f.delay=v},{numeric:true})+field("Repeat every how many minutes",f.repeat,v=>{f.repeat=v},{numeric:true,hint:"0 runs it once"})
        +'<div class="acts">'+action("Schedule",async()=>{const r=await change("/api/chat/do",{chat:a.chat,do:"schedule",agent:f.agent,text:f.text,delay:parseInt(f.delay,10),repeat:parseInt(f.repeat||"0",10)},{done:"Scheduled"});if(r&&page?.form===f){page.form=null;drawPage()}},"primary")+"</div>"
        +(d.schedules.length?section("Waiting"):"")+d.schedules.map((s,n)=>'<div class="box"><b>'+esc(s.agent)+"</b><small>"+esc((s.when==="now"?"Due now":"In "+s.when)+" · "+every(s.every))+"</small><div>"+esc(s.text)+'</div><div class="acts">'+action("Cancel",()=>change("/api/chat/do",{chat:a.chat,do:"unschedule",n,next:s.next}),"danger")+"</div></div>").join("");
    }
  },
  notes:{
    title:()=>"Project notes",
    load:a=>api("/api/notes"+q(a)),
    draw(d,a){
      const edit=n=>openPage("note",{chat:a.chat,note:n||{id:"",title:"",content:"",tags:[]}});
      return note("Saved across chats and teammates in this project. Keep secrets out of notes.")+'<div class="acts">'+action("Add note",()=>edit(),"primary")+"</div>"
        +searchable("Search notes",d.notes,n=>n.title+" "+n.content+" "+n.tags.join(" "),n=>row(n.title,"",()=>edit(n),n.author+(n.tags.length?" · "+n.tags.join(", "):"")));
    }
  },
  note:{
    title:a=>a.note.id?"Edit note":"New note",
    load:async a=>a.note,
    draw(n,a){
      const f=page.form||(page.form={title:n.title,content:n.content,tags:n.tags.join(", ")});
      return field("Title",f.title,v=>{f.title=v},{max:120})+field("Note",f.content,v=>{f.content=v},{area:true,rows:8,ph:"Decision, convention or a fix that worked"})+field("Tags, separated by commas",f.tags,v=>{f.tags=v})
        +'<div class="acts">'+action("Save",async()=>{const r=await change("/api/notes",{chat:a.chat,id:n.id,title:f.title,content:f.content,tags:f.tags.split(",")},{quiet:true});if(r&&page?.name==="note")history.back()},"primary")
        +(n.id?action("Delete",()=>confirmSheet("Delete this note?","It is removed for every chat in this project.","Delete",async()=>{const r=await change("/api/notes",{chat:a.chat,forget:n.id},{quiet:true});if(r&&page?.name==="note")history.back()}),"danger"):"")+"</div>";
    }
  },
  handoff:{
    title:()=>"Hand off",
    load:a=>api("/api/chat"+q(a)),
    draw(d,a){
      const last=[...(data?.chat?.items||[])].reverse().find(x=>x.kind==="text"&&x.who!=="You"&&!x.live&&!x.peer);
      const f=page.form||(page.form={to:d.others[0]?.id,text:""});
      return note("Send a brief to another chat in this project. Only the text below is transferred.")
        +row("Send to",d.others.find(o=>o.id===f.to)?.title||"Choose a chat",()=>choose("Send to",d.others.map(o=>({id:o.id,label:o.title})),f.to,v=>{f.to=v;drawPage()}))
        +field("Brief",f.text,v=>{f.text=v},{area:true,rows:8})
        +'<div class="acts">'+(last?action("Use latest reply",()=>{f.text=last.text;drawPage()}):"")
        +action("Send",async()=>{const r=await change("/api/chat/do",{chat:a.chat,do:"handoff",to:f.to,text:f.text},{quiet:true,done:"Sent"});if(r&&page?.name==="handoff")history.back()},"primary")+"</div>";
    }
  },
  folder:{
    title:a=>a.chat?"Choose a project":"New chat",
    load:()=>api("/api/projects"),
    draw(d,a){
      const open=async body=>{
        try{const r=await api("/api/new",body);if(page?.name==="folder")swapTo(r.id)}catch(e){if(e.message!=="pair")toast(e.message)}
      };
      const pick=async cwd=>{
        if(!a.chat)return open({cwd});
        const r=await change("/api/chat/set",{chat:a.chat,field:"mode",value:a.mode,cwd},{quiet:true});
        if(r&&page?.name==="folder")history.back();
      };
      return (a.chat?note("The conversation moves into this project and the agents work there from now on."):row("Just talk","",()=>open({talk:true}),"Chat without files")+section("Work on a project"))
        +searchable("Find a project",d.projects,p=>p.name+" "+p.cwd,p=>row(p.name,"",()=>pick(p.cwd),p.cwd));
    }
  },
  archived:{
    title:()=>"Archived chats",
    load:()=>api("/api/archived"),
    draw:d=>searchable("Find an archived chat",d.chats,c=>c.title+" "+c.project,c=>'<div class="split">'+row(c.title,"",()=>openChat(c.id),c.project+" · "+ago(c.updated))+'<button class="act"'+on(()=>change("/api/chat/set",{chat:c.id,field:"archived",value:false}))+">Restore</button></div>")
  },
  // ---- settings ----
  settings:{
    title:()=>"Settings",
    load:()=>api("/api/settings"),
    draw:d=>row("Connections",d.team.length+" on",()=>openPage("connections"),"Agents you can chat with")
      +row("Chat defaults","",()=>openPage("defaults"),"Model, effort and access for new chats")
      +row("Personality","",()=>openPage("personality"),"How each agent talks, and shared rules")
      +row("Teamwork","",()=>openPage("teamwork"),"What the agents share and who does what")
      +row("Skills","",()=>openPage("skills",{chat:cur||""}))
      +row("MCP servers","",()=>openPage("mcp",{chat:cur||""}))
      +row("Notifications","",()=>openPage("alerts"),"Sounds on your PC")
      +row("General","",()=>openPage("general"))
      +row("Usage and limits","",()=>openPage("usage"))
      +note("Keys, sign-in, program paths, themes and phone pairing stay on your PC. Tandem "+d.version)
  },
  connections:{
    title:()=>"Connections",
    load:()=>api("/api/connections"),
    draw(d){
      const line=a=>'<div class="split">'+row(a.name,"",()=>openPage("connection",{agent:a.name}),[a.plan&&a.status==="Subscription"?a.plan+" subscription":a.status,a.on?a.model:""].filter(Boolean).join(" · "))
        +'<button class="set only" role="switch" aria-label="'+attr(a.name)+' in the team" aria-checked="'+a.on+'"'+on(()=>switchAgent(a,!a.on))+'><i class="sw"></i></button></div>';
      const group=(t,l)=>l.length?section(t)+l.map(line).join(""):"";
      return group("On",d.agents.filter(a=>a.on))+group("Programs on your PC",d.agents.filter(a=>!a.on&&!a.api))+group("Direct APIs and local models",d.agents.filter(a=>!a.on&&a.api));
    }
  },
  connection:{
    title:a=>a.agent,
    load:async a=>(await api("/api/connections")).agents.find(x=>x.name===a.agent),
    draw(d,a){
      const set=(field,value)=>change("/api/connection",{agent:a.agent,field,value});
      const again=()=>change("/api/connection",{agent:a.agent,field:"reconnect"},{done:"Looking again"}).then(()=>setTimeout(()=>{if(page?.args===a)refreshPage()},2500));
      let h=note(d.status+(d.plan?" · "+d.plan:""))+(d.error?'<p class="hint badtext">'+esc(d.error)+"</p>":"");
      h+=toggle("Available in chat",d.on,v=>switchAgent(d,v))+row("Defaults for new chats",d.model,()=>openPage("agent",{chat:"",agent:a.agent}));
      if(d.tools!=null)h+=toggle("Send Tandem tools with requests",d.tools,v=>set("tools",v),"Turn off for text-only models.")
        +toggle("Terminal access",d.terminal,v=>v?confirmSheet("Allow terminal commands?","In writable Code chats "+a.agent+" can ask to run commands as you. You approve them once or for the chat, and output goes to this provider.","Allow",()=>set("terminal",true),"primary"):set("terminal",false),"For writable Code chats. You approve commands.");
      if(d.cache!=null)h+=toggle("Prompt caching",d.cache,v=>set("cache",v),"Reuse matching prompts for five minutes. Writes cost more and reads cost less.");
      return h+'<div class="acts">'+action(d.api?"Refresh models":"Reconnect",()=>d.busy&&!d.api?confirmSheet("Reconnect "+a.agent+"?","It is working now. Its current reply may stop.","Reconnect",again):again())+"</div>";
    }
  },
  defaults:{
    title:()=>"Chat defaults",
    load:()=>api("/api/settings"),
    draw(d){
      const set=(field,value)=>change("/api/settings/set",{field,value}),flow=d.flows.find(f=>f.id===d.flow);
      const line=a=>row(a.name,"",()=>openPage("agent",{chat:"",agent:a.name}),[a.model,a.effort,a.access].filter(Boolean).join(" · "));
      return note("New chats start with these. You can change them in each chat.")+section("Your team")+d.agents.filter(a=>a.team).map(line).join("")
        +section("Team")+'<div class="set"><span class="l">Send to</span></div><div class="chips">'+d.team.map(n=>'<button aria-pressed="'+d.target.includes(n)+'"'+on(()=>{
          const l=d.target.filter(x=>d.team.includes(x)),next=l.includes(n)?l.filter(x=>x!==n):[...l,n];
          if(next.length)set("target",next);else toast("Pick at least one agent")})+">"+esc(n)+"</button>").join("")+"</div>"
        +row("Team replies",flow.label,()=>choose("Team replies",d.flows,d.flow,v=>set("flow",v)),flow.hint)
        +row("Goes first",d.lead,()=>choose("Goes first",d.team.map(n=>({id:n,label:n})),d.lead,v=>set("lead",v)))
        +stepper("Rounds at most",d.rounds,1,12,v=>set("rounds",v))
        +section("Other agents")+d.agents.filter(a=>!a.team).map(line).join("");
    }
  },
  personality:{
    title:()=>"Personality",
    load:()=>api("/api/settings"),
    draw:d=>note("Changes apply from each agent's next message.")+d.agents.filter(a=>a.team).map(a=>row(a.name,a.persona,()=>openPage("persona",{agent:a.name}))).join("")
      +section("Shared rules")+field("Rules for every agent in every chat",d.shared_rules,v=>quietly("/api/settings/set",{field:"shared_rules",value:v}),{area:true,rows:7})
  },
  persona:{
    title:a=>a.agent,
    load:()=>api("/api/settings"),
    draw(d,a){
      const me=d.agents.find(x=>x.name===a.agent);
      return radio(d.personas.map(p=>({id:p.name,label:p.name,hint:p.hint})),me.persona,o=>change("/api/settings/set",{agent:a.agent,field:"persona",value:o.id}))
        +field("Anything else "+a.agent+" should always do",me.custom,v=>quietly("/api/settings/set",{agent:a.agent,field:"custom",value:v}),{area:true,rows:5});
    }
  },
  teamwork:{
    title:()=>"Teamwork",
    load:()=>api("/api/settings"),
    draw(d){
      const set=(field,value)=>change("/api/settings/set",{field,value}),bots=[
        {id:"manual",label:"Manual",hint:"You assign cloud tasks. Agents can check status."},
        {id:"approval",label:"Approval",hint:"Review agent requests in Studio on your PC before sending."},
        {id:"autonomous",label:"Autonomous",hint:"Agents send tasks to your cloud bots without asking. Task text leaves your PC and uses your shared plan."}];
      let h=toggle("Share the conversation",d.share_context,v=>set("share_context",v),"Each agent receives the messages since its last turn.")
        +toggle("Agent messages",d.peer_tools,v=>set("peer_tools",v),"Agents can message each other within their own permissions.")
        +stepper("Message limit",d.peer_limit,1,60,v=>set("peer_limit",v),"Between agents, for each message you send")
        +toggle("Share tools between agents",d.share_mcp,v=>set("share_mcp",v),"In new chats, agents can use each other's servers and skills.")
        +toggle("Browser access",d.browser_tools,v=>set("browser_tools",v),"Agents can read and click pages in the browser panel.");
      h+=section("Agent strengths","Agents use these notes to decide who takes each task.")+d.agents.filter(a=>a.team).map(a=>field(a.name,a.strength,v=>quietly("/api/settings/set",{agent:a.name,field:"strength",value:v}),{max:400,ph:"For example: writing and fixing code"})).join("");
      h+=section("Grok Bot delegation")+radio(bots,d.bot_mode,o=>{if(o.id===d.bot_mode)return;o.id==="autonomous"?confirmSheet("Let agents use your bots without asking?",o.hint,"Allow",()=>set("bot_mode",o.id)):set("bot_mode",o.id)});
      if(d.bot_mode==="autonomous")h+=stepper("Tasks per message",d.bot_request,1,40,v=>set("bot_request",v))+stepper("Tasks at once",d.bot_concurrent,1,32,v=>set("bot_concurrent",v))+stepper("At once per bot",d.bot_each,1,10,v=>set("bot_each",v))+stepper("Tasks per hour",d.bot_hourly,1,200,v=>set("bot_hourly",v));
      return h+stepper("Follow-up depth",d.bot_depth,0,8,v=>set("bot_depth",v),"Zero disables follow-ups");
    }
  },
  skills:{
    title:()=>"Skills",
    load:a=>listed(a,"skills"),
    draw(d,a){
      const all=d.skills.flatMap(g=>g.rows.map(r=>({...r,agent:g.agent,fixed:g.fixed})));
      return note("Switches for Claude apply in Tandem. ChatGPT's also change Codex. Other agents manage their own.")+(all.length?searchable("Search "+all.length+" skills",all,r=>r.name+" "+r.agent+" "+r.hint,r=>{
        const hint=[r.agent,r.scope,r.hint].filter(Boolean).join(" · ");
        return r.fixed?'<div class="set"><span class="l">'+esc(r.name)+"<small>"+esc(hint)+"</small></span></div>":toggle(r.name,r.on,v=>change("/api/skill",{agent:r.agent,name:r.name,scope:r.scope,chat:a.chat,value:v}),hint);
      }):'<div class="empty">Looking for skills…</div>');
    }
  },
  mcp:{
    title:()=>"MCP servers",
    load:a=>listed(a,"mcp"),
    draw:d=>note("Tools each agent can use. Add or remove servers on your PC. Claude's switches need a running Claude chat.")+d.mcp.map(g=>section(g.agent)+(g.rows.map(r=>toggle(r.name,r.on,v=>change("/api/mcp",{agent:g.agent,name:r.name,value:v}))).join("")||note("None configured"))).join("")
  },
  alerts:{
    title:()=>"Notifications",
    load:()=>api("/api/settings"),
    draw(d){
      const set=(field,value,more)=>change("/api/settings/set",{field,value,...more});
      return note("These play on your PC.")+toggle("Mute all sounds",d.mute_sounds,v=>set("mute_sounds",v))+toggle("Flash the taskbar",d.notify,v=>set("notify",v),"When Tandem is in the background")
        +section("Sounds")+d.cues.map(c=>toggle(c.label,c.on,v=>set("cue",v,{cue:c.id}))).join("");
    }
  },
  general:{
    title:()=>"General",
    load:()=>api("/api/settings"),
    draw(d){
      const t=(field,label,hint)=>toggle(label,d[field],v=>change("/api/settings/set",{field,value:v}),hint);
      return section("Project")+t("undo","Let me undo an agent's changes","Keeps changed files for up to 14 days. Needs Git.")
        +section("Chat window on your PC")+t("send_on_enter","Enter sends the message")+t("show_thinking","Show thinking")+t("compact_tools","Group tool use")+t("expand_tools","Open file edits in the chat")
        +section("Updates")+t("check_updates","Check on startup")+(d.check_updates?t("install_updates","Install automatically","Takes effect next time you open Tandem"):"");
    }
  },
  usage:{
    title:()=>"Usage and limits",
    load:()=>api("/api/usage"),
    draw(d){
      const top=Math.max(1,...d.days.map(x=>x.total)),peak=d.days.find(x=>x.total===top);
      const again=()=>change("/api/usage/refresh",{},{quiet:true}).then(()=>setTimeout(()=>{if(page?.name==="usage")refreshPage()},2500));
      return section("Tokens in Tandem, last 14 days",peak?"Busiest: "+peak.day+" with "+peak.label+". Tap a bar for its day.":"Send a message to start tracking.")
        +(peak?'<div class="bars">'+d.days.map(x=>'<button aria-label="'+attr(x.day+", "+x.label+" tokens")+'"'+on(()=>toast(x.day+" · "+x.label+" tokens"))+'><i style="height:'+(x.total?Math.max(3,x.total*100/top):0)+'%"></i></button>').join("")+'</div><div class="ends"><span>'+esc(d.days[0]?.day||"")+"</span><span>Today</span></div>":"")
        +(d.spend?note("API spend since tracking began: "+d.spend+" over "+d.requests+" requests"):"")
        +section("Account limits")+d.agents.map(a=>'<div class="box"><b>'+esc(a.name)+"</b><small>"+esc([a.plan,a.tokens+" tokens in 14 days"].filter(Boolean).join(" · "))+"</small>"
          +(a.limits.map(l=>'<div class="limit"><span>'+esc(l.label)+"</span><span>"+Math.round(l.used)+"% used"+(l.resets?" · resets in "+esc(l.resets):"")+'</span><div class="meter'+(l.used>=90?" high":"")+'"><i style="width:'+Math.min(100,l.used)+'%"></i></div></div>').join("")||"<small>No limits reported</small>")+"</div>").join("")
        +'<div class="acts">'+action("Refresh",again)+"</div>";
    }
  }
};

/** Skills and servers are looked up on the PC, so ask once and look again shortly after. */
async function listed(a,what){
  const mine=page;
  if(!mine.asked){
    mine.asked=true;
    await api("/api/tools/refresh",{what,chat:a.chat});
    for(const wait of [1200,4000,9000])setTimeout(()=>{if(page===mine&&!$("pbody").contains(document.activeElement))refreshPage()},wait);
  }
  return api("/api/tools");
}
function switchAgent(a,v){
  const go=()=>change("/api/connection",{agent:a.name,field:"on",value:v});
  if(!v&&a.busy)confirmSheet("Turn "+a.name+" off?","It is working now. You can stop it in its chat first.","Turn off",go);else go();
}
const diff=t=>'<pre class="diff">'+esc(t).split("\n").map(l=>'<span class="'+(l[0]==="+"?"add":l[0]==="-"?"del":l.startsWith("@@")?"at":"")+'">'+(l||" ")+"</span>").join("")+"</pre>";
const undoTurn=(chat,u)=>confirmSheet("Undo "+u.agent+"'s changes?","These go back to how they were before that turn: "+u.files.slice(0,8).join(", ")+(u.count>8?" and "+(u.count-8)+" more":"")+". A file someone changed again since is left as it is.","Undo",()=>change("/api/chat/do",{chat,do:"undo",agent:u.agent,turn:u.turn}));
async function download(chat){
  try{
    const r=await api("/api/export"+q({chat})),url=URL.createObjectURL(new Blob([r.text],{type:"text/markdown"})),l=document.createElement("a");
    l.href=url;l.download=r.name.replace(/[\\/:*?"<>|]/g,"-")+".md";document.body.append(l);l.click();l.remove();
    setTimeout(()=>URL.revokeObjectURL(url),60000);
  }catch(e){if(e.message!=="pair")toast(e.message)}
}
function copyText(t){
  // Plain http pages have no clipboard API.
  const box=document.createElement("textarea");box.value=t;box.readOnly=true;box.style="position:fixed;opacity:0";
  ($("sheet").open?$("sheet"):document.body).append(box);box.select();box.setSelectionRange(0,t.length);
  const ok=document.execCommand("copy");box.remove();toast(ok?"Copied":"Could not copy. Select the text instead.");
}

// ---- inside a chat ----
async function messageMenu(c,it){
  let full=it.text;
  if(it.cut){try{full=(await api("/api/text"+q({chat:c.id,item:it.id}))).text}catch(e){if(e.message!=="pair")toast(e.message);return}}
  if(cur!==c.id||page)return;
  const act=(what,more)=>change("/api/chat/do",{chat:c.id,do:what,item:it.id,...more});
  const user=it.who==="You",pinned=c.pins.includes(it.id),undo=c.undos.find(u=>u.agent===it.who&&u.turn===it.turn);
  const after=user&&c.items.slice(c.items.findIndex(x=>x.id===it.id)+1).some(x=>c.undos.some(u=>u.agent===x.who&&u.turn===x.turn));
  sheet(user?"Your message":it.who,()=>{
    const go=f=>()=>{closeSheet();f()};
    let h=row("Copy","",go(()=>copyText(full)))+row(pinned?"Unpin":"Pin for the agents","",go(()=>act("pin",{value:!pinned})));
    if(user){
      const edit=undoToo=>askSheet("Edit and resend",{label:"Message",value:full,area:true,rows:8,button:"Resend",hint:undoToo?"File changes made since are undone first.":"The agents are told to go by this one instead."},v=>act("edit",{text:v,undo:undoToo}));
      h+=row("Edit and resend","",()=>edit(false));
      if(after)h+=row("Undo changes since, edit and resend","",()=>edit(true));
    }else if(c.agents.some(a=>a.name===it.who)){
      h+=row("Ask "+it.who+" again","",go(()=>act("retry",{to:it.who})));
      if(c.agents.length>1)h+=row("Ask someone else","",()=>choose("Ask instead",c.agents.filter(a=>a.name!==it.who).map(a=>({id:a.name,label:a.name,hint:a.model})),"",v=>act("retry",{to:v})));
    }
    h+=row("Fork chat from here","",go(async()=>{const r=await act("fork");if(r?.id)openChat(r.id)}));
    if(undo)h+=row("Undo its file changes",String(undo.count),()=>undoTurn(c.id,undo),"","bad");
    return h;
  });
}
function workCards(c){
  const w=c.work;let h="";
  for(const p of w.interrupted)h+='<div class="card"><small>Interrupted, to '+esc(p.to)+"</small><div>"+esc(p.text)+'</div><div class="row"><button class="primary" data-work="interrupted" data-id="'+esc(p.id)+'" data-yes>Resume</button><button data-work="interrupted" data-id="'+esc(p.id)+'">Dismiss</button></div></div>';
  for(const t of w.tasks)h+='<div class="card"><small>'+esc(t.state)+" · "+esc(t.to)+"</small><div>"+esc(t.title)+"</div>"+(t.dismiss?'<div class="row">'+(t.resume?'<button class="primary" data-work="task" data-id="'+esc(t.id)+'" data-yes>Resume</button>':"")+'<button data-work="task" data-id="'+esc(t.id)+'">Dismiss</button></div>':"")+"</div>";
  for(const p of w.queue)h+='<div class="card"><small>Next, to '+esc(p.to)+"</small><div>"+esc(p.text)+'</div><div class="row"><button data-work="edit" data-id="'+esc(p.id)+'">Edit</button><button data-work="unqueue" data-id="'+esc(p.id)+'">Remove</button></div></div>';
  return h;
}
function wireChat(c){
  document.querySelectorAll("#msgs [data-menu]").forEach(b=>b.onclick=()=>messageMenu(c,c.items.find(x=>x.id===b.dataset.menu)));
  document.querySelectorAll("#msgs [data-work]").forEach(b=>b.onclick=async()=>{
    b.disabled=true;
    const edit=b.dataset.work==="edit",r=await change("/api/chat/do",{chat:c.id,do:edit?"unqueue":b.dataset.work,id:b.dataset.id,value:b.hasAttribute("data-yes")});
    if(edit&&r){
      const d=draft(c.id);d.text=d.text.trim()?r.text+"\n\n"+d.text:r.text;
      if(cur===c.id){input.value=d.text;fitInput();updateComposer();input.focus()}
    }
  });
}
/** The model, or how the team replies, beside the recipients. */
function renderTune(c){
  const names=picked.names,b=$("tune"),one=names.length===1?c.agents.find(a=>a.name===names[0]):null;
  b.classList.toggle("hidden",!names.length);
  const label=one?[one.model||"Default model",one.effort].filter(Boolean).join(" · "):c.flow;
  b.innerHTML="<span>"+esc(label)+"</span>";
  b.setAttribute("aria-label",one?"Change "+one.name+"'s model, now "+label:"Change how the team replies, now "+label);
  b.onclick=()=>one?openPage("agent",{chat:c.id,agent:one.name}):openPage("chat",{chat:c.id});
  const steer=one?.busy&&!draft(c.id).images.length&&draft(c.id).text.trim();
  $("steer").classList.toggle("hidden",!steer);
  $("steer").onclick=async()=>{
    const d=draft(c.id),text=d.text.trim();
    d.sending=true;updateComposer();
    const r=await change("/api/chat/do",{chat:c.id,do:"steer",agent:one.name,text});
    d.sending=false;
    if(r){d.text="";if(cur===c.id){input.value="";fitInput()}}
    if(cur===c.id)updateComposer();
  };
}
async function saveTarget(c){
  const mine=picked,names=[...picked.names];
  const r=await change("/api/chat/set",{chat:c.id,field:"target",value:names},{quiet:true});
  if(r&&picked===mine&&names.join()===mine.names.join())mine.changed=false;
}

// Commands, offered while a message is only "/something".
let commands=null;
async function suggest(){
  const box=$("slash"),m=/^\/(\S*)$/.exec(input.value);
  if(!m||!cur)return box.classList.add("hidden");
  if(!commands){try{commands=(await api("/api/commands")).commands}catch{return}return suggest()}
  const hits=commands.filter(c=>c.name.toLowerCase().includes(m[1].toLowerCase())).slice(0,6);
  box.innerHTML=hits.map((c,n)=>'<button data-n="'+n+'"><b>/'+esc(c.name)+"</b> <small>"+esc(c.hint)+"</small></button>").join("");
  box.classList.toggle("hidden",!hits.length);
  box.querySelectorAll("button").forEach(b=>b.onclick=()=>{input.value="/"+hits[+b.dataset.n].name+" ";draft(cur).text=input.value;box.classList.add("hidden");updateComposer();input.focus()});
}
input.addEventListener("input",suggest);

// ---- chat list ----
// Titles filter at once. Message text is searched on the PC.
let searching=0;
$("search").addEventListener("input",()=>{
  clearTimeout(searching);found=new Set();
  const text=$("search").value.trim();
  if(text.length<3)return;
  searching=setTimeout(async()=>{
    try{const r=await api("/api/search"+q({q:text}));if($("search").value.trim()===text){found=new Set(r.ids);if(!cur&&!page&&data)renderList()}}catch{}
  },350);
});
$("newchat").onclick=()=>openPage("folder");

history.replaceState({d:0},"");
start();
