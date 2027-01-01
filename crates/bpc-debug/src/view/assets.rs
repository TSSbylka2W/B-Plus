pub const CSS: &str = r":root{--bg:#1e1e1e;--bg2:#252526;--fg:#d4d4d4;--dim:#7a8594;--accent:#0e639c;--hl:#264f78;--hit:#4b3d1a}
*{box-sizing:border-box}
body{margin:0;font-family:Consolas,'Segoe UI',monospace;background:var(--bg);color:var(--fg);font-size:13px}
header{display:flex;align-items:center;gap:12px;padding:8px 12px;background:var(--bg2);border-bottom:1px solid #3c3c3c}
header h1{font-size:13px;margin:0;font-weight:600;color:#fff}
nav{display:flex;gap:4px;margin-left:auto}
nav button{background:transparent;color:var(--dim);border:1px solid transparent;padding:4px 10px;border-radius:3px;cursor:pointer;font-size:12px;font-family:inherit}
nav button:hover{color:#fff}
nav button.active{color:#fff;border-color:var(--accent);background:#0e639c44}
main{display:grid;grid-template-columns:minmax(300px,38%) 1fr;height:calc(100vh - 78px)}
section{overflow:auto;padding:8px 0}
section.left{border-right:1px solid #3c3c3c}
pre{margin:0;font-family:inherit;font-size:12px;line-height:18px}
.row{display:flex;gap:8px;white-space:pre;padding:0 8px}
.ln{width:44px;min-width:44px;text-align:right;color:var(--dim);user-select:none}
.code{white-space:pre-wrap;word-break:break-word}
.sline{cursor:pointer}
.sline:hover{background:#2a2d2e}
.sline.active{background:var(--hl)}
.pane{display:none;padding:4px 12px}
.pane.active{display:block}
.ins{display:block;white-space:pre;padding:0 4px}
.ins.hit{background:var(--hit)}
.ins.cur{box-shadow:inset 2px 0 0 #c586c0}
footer{padding:5px 12px;color:var(--dim);border-top:1px solid #3c3c3c;font-size:11px}";

pub const JS: &str = r"const tabs=document.querySelectorAll('nav button');
const panes=document.querySelectorAll('.pane');
const lines=document.querySelectorAll('.sline');
function show(name){tabs.forEach(b=>b.classList.toggle('active',b.dataset.pane===name));
panes.forEach(p=>p.classList.toggle('active',p.dataset.pane===name));}
tabs.forEach(b=>b.addEventListener('click',()=>show(b.dataset.pane)));
lines.forEach(el=>el.addEventListener('click',()=>{
lines.forEach(l=>l.classList.remove('active'));
el.classList.add('active');
const line=el.dataset.line;
document.querySelectorAll('.ins').forEach(i=>i.classList.toggle('hit',i.dataset.line===line));}));
show('mir');";
