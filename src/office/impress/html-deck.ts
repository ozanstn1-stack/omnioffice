/** Offline standalone HTML5 interactive presentation exporter 2.0 (zero external URLs). */
import type { Deck } from "../../lib/office-types";
import { inheritedObjects } from "./selection";
import { slideToSvg } from "./slide-export";
import { THEMES } from "./presets";

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function safeJson(value: unknown): string {
  return JSON.stringify(value).replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026");
}

function buildFooterText(deck: Deck, slideIndex: number): string | undefined {
  const f = deck.footer;
  if (!f?.enabled) return undefined;
  const parts: string[] = [];
  if (f.showText && f.text) parts.push(f.text);
  if (f.showDate && f.dateText) parts.push(f.dateText);
  if (f.showSlideNumber) parts.push(String(slideIndex + 1));
  return parts.length > 0 ? parts.join("  ·  ") : undefined;
}

/** Converts a Deck into a self-contained single-file HTML5 slide deck (v2.0). */
export function deckToStandaloneHtml(deck: Deck, title?: string): string {
  const theme = THEMES.find((t) => t.id === deck.theme) ?? THEMES[0];
  const visible = deck.slides.filter((s) => !s.hidden);
  const slides = visible.length > 0 ? visible : deck.slides;
  const widthPt = deck.size?.widthPt || 960;
  const heightPt = deck.size?.heightPt || 540;
  const docTitle = escapeHtml((title || deck.title || "Presentation").trim());

  const slideData = slides.map((slide, idx) => {
    const master = (deck.masters ?? []).find((m) => m.id === slide.masterId) ?? deck.masters?.[0] ?? null;
    const withBg = slide.background
      ? slide
      : { ...slide, background: master?.background ?? theme?.background ?? "#ffffff" };
    const extra = inheritedObjects(deck, slide);
    return {
      svg: slideToSvg(withBg, widthPt, heightPt, extra, buildFooterText(deck, idx)),
      notes: slide.notes ?? "",
      transition: slide.transition ?? "none",
      transitionMs: Number(slide.transitionMs) || 350,
    };
  });

  const payload = safeJson(slideData);

  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>${docTitle}</title>
<style>
  *{box-sizing:border-box;margin:0;padding:0}
  body{background:#0f172a;color:#f8fafc;font-family:system-ui,-apple-system,sans-serif;height:100vh;display:flex;flex-direction:column;overflow:hidden}
  .stage{position:relative;flex:1;display:flex;align-items:center;justify-content:center;padding:16px;min-height:0}
  .frame{position:relative;width:100%;max-width:1280px;max-height:100%;aspect-ratio:${widthPt}/${heightPt};box-shadow:0 20px 60px rgba(0,0,0,.55);border-radius:6px;overflow:hidden;background:#fff}
  .frame svg{width:100%;height:100%;display:block}
  .frame.tx-fade{animation:fadeIn var(--tx-ms,350ms) ease}
  .frame.tx-slide,.frame.tx-push{animation:slideIn var(--tx-ms,350ms) ease}
  .frame.tx-wipe{animation:wipeIn var(--tx-ms,350ms) ease}
  @keyframes fadeIn{from{opacity:0}to{opacity:1}}
  @keyframes slideIn{from{transform:translateX(28px);opacity:.25}to{transform:translateX(0);opacity:1}}
  @keyframes wipeIn{from{clip-path:inset(0 100% 0 0)}to{clip-path:inset(0 0 0 0)}}
  .laser-dot{position:fixed;width:14px;height:14px;border-radius:99px;background:rgba(239,68,68,.95);box-shadow:0 0 12px 4px rgba(239,68,68,.7);pointer-events:none;transform:translate(-50%,-50%);display:none;z-index:50}
  .stage.laser{cursor:none}
  .curtain{position:fixed;inset:0;z-index:40;display:none;pointer-events:auto}
  .curtain.black{display:block;background:#000}
  .curtain.white{display:block;background:#fff}
  .overview{position:fixed;inset:0;background:rgba(2,6,23,.96);z-index:60;display:none;padding:20px;overflow:auto}
  .overview.open{display:block}
  .ov-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:14px;max-width:1280px;margin:16px auto 0}
  .ov-card{background:#1e293b;border:2px solid #334155;border-radius:8px;overflow:hidden;cursor:pointer;padding:0;color:inherit;text-align:left}
  .ov-card.active{border-color:#38bdf8}
  .ov-thumb svg{width:100%;height:auto;display:block}
  .ov-num{padding:4px 8px;font-size:12px;color:#cbd5e1}
  .notes{background:#1e293b;border-top:1px solid #334155;padding:10px 18px;font-size:14px;line-height:1.45;max-height:24vh;overflow:auto;display:none}
  .notes.open{display:block}
  .bar{display:flex;align-items:center;gap:8px;padding:8px 14px;background:#020617;border-top:1px solid #1e293b;flex-wrap:wrap}
  .bar button{background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:6px;padding:4px 10px;cursor:pointer;font-size:12px}
  .bar button:hover,.bar button.on{background:#334155;border-color:#38bdf8}
  .prog{flex:1;min-width:80px;height:4px;background:#1e293b;border-radius:99px;overflow:hidden}
  .prog>div{height:100%;background:#38bdf8;transition:width .18s ease}
  .count,.timer{font-variant-numeric:tabular-nums;font-size:12px;color:#cbd5e1;min-width:48px;text-align:center}
</style>
</head>
<body>
<div class="stage" id="stage"><div class="frame" id="frame"></div></div>
<div class="curtain" id="curtain"></div>
<div class="laser-dot" id="laserDot"></div>
<section class="overview" id="overview" aria-label="Slide overview">
  <div style="display:flex;justify-content:space-between;align-items:center;max-width:1280px;margin:0 auto">
    <strong>Overview (Esc)</strong>
    <button type="button" id="ovClose" style="background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:6px;padding:4px 12px;cursor:pointer">Close</button>
  </div>
  <div class="ov-grid" id="ovGrid"></div>
</section>
<aside class="notes" id="notes"></aside>
<footer class="bar">
  <button type="button" id="prev">&#9664;</button>
  <span class="count" id="count"></span>
  <button type="button" id="next">&#9654;</button>
  <div class="prog"><div id="fill"></div></div>
  <span class="timer" id="timer">00:00</span>
  <button type="button" id="btnTimer">Pause</button>
  <button type="button" id="btnTimerReset">Reset</button>
  <button type="button" id="btnGrid">Grid (O)</button>
  <button type="button" id="btnLaser">Laser (L)</button>
  <button type="button" id="btnBlack">B</button>
  <button type="button" id="btnWhite">W</button>
  <button type="button" id="btnNotes">Notes (N)</button>
  <button type="button" id="btnFs">Fullscreen (F)</button>
</footer>
<script>
(function(){
  var slides = ${payload};
  var idx = 0;
  var hashMatch = /^#slide-(\\d+)$/.exec(location.hash);
  if (hashMatch) idx = Math.max(0, Math.min(slides.length - 1, Number(hashMatch[1]) - 1));
  var stage = document.getElementById("stage");
  var frame = document.getElementById("frame");
  var notes = document.getElementById("notes");
  var count = document.getElementById("count");
  var fill = document.getElementById("fill");
  var curtain = document.getElementById("curtain");
  var laserDot = document.getElementById("laserDot");
  var overview = document.getElementById("overview");
  var ovGrid = document.getElementById("ovGrid");
  var timerEl = document.getElementById("timer");
  var btnTimer = document.getElementById("btnTimer");
  var btnLaser = document.getElementById("btnLaser");
  var laserOn = false;
  var secs = 0;
  var timerOn = true;
  function fmt(s){ var m = Math.floor(s/60), r = s%60; return String(m).padStart(2,"0")+":"+String(r).padStart(2,"0"); }
  setInterval(function(){ if(timerOn){ secs += 1; timerEl.textContent = fmt(secs); } }, 1000);
  function renderOverview(){
    ovGrid.innerHTML = "";
    slides.forEach(function(s, i){
      var b = document.createElement("button");
      b.type = "button";
      b.className = "ov-card" + (i === idx ? " active" : "");
      b.innerHTML = '<div class="ov-thumb">' + s.svg + '</div><div class="ov-num">' + (i + 1) + '</div>';
      b.onclick = function(){ overview.classList.remove("open"); go(i); };
      ovGrid.appendChild(b);
    });
  }
  function render(){
    if(!slides.length){ frame.innerHTML=""; count.textContent="0 / 0"; fill.style.width="0%"; return; }
    var s = slides[idx];
    frame.className = "frame";
    frame.style.setProperty("--tx-ms", (s.transitionMs || 350) + "ms");
    void frame.offsetWidth;
    if(s.transition && s.transition !== "none") frame.classList.add("tx-" + s.transition);
    frame.innerHTML = s.svg;
    notes.textContent = s.notes || "(No speaker notes)";
    count.textContent = (idx + 1) + " / " + slides.length;
    fill.style.width = (((idx + 1) / slides.length) * 100) + "%";
    if(history.replaceState) history.replaceState(null, "", "#slide-" + (idx + 1));
  }
  function go(n){ if(!slides.length) return; idx = Math.max(0, Math.min(slides.length - 1, n)); curtain.className="curtain"; render(); }
  function toggleCurtain(mode){ curtain.className = curtain.className.indexOf(mode) >= 0 ? "curtain" : "curtain " + mode; }
  function toggleOverview(){ if(overview.classList.contains("open")) overview.classList.remove("open"); else { renderOverview(); overview.classList.add("open"); } }
  function toggleLaser(){ laserOn = !laserOn; stage.classList.toggle("laser", laserOn); btnLaser.classList.toggle("on", laserOn); if(!laserOn) laserDot.style.display="none"; }
  document.addEventListener("mousemove", function(e){ if(laserOn){ laserDot.style.display="block"; laserDot.style.left=e.clientX+"px"; laserDot.style.top=e.clientY+"px"; } });
  document.getElementById("prev").onclick = function(){ go(idx - 1); };
  document.getElementById("next").onclick = function(){ go(idx + 1); };
  document.getElementById("btnTimer").onclick = function(){ timerOn = !timerOn; btnTimer.textContent = timerOn ? "Pause" : "Resume"; };
  document.getElementById("btnTimerReset").onclick = function(){ secs = 0; timerEl.textContent = "00:00"; };
  document.getElementById("btnGrid").onclick = toggleOverview;
  document.getElementById("ovClose").onclick = function(){ overview.classList.remove("open"); };
  document.getElementById("btnLaser").onclick = toggleLaser;
  document.getElementById("btnBlack").onclick = function(){ toggleCurtain("black"); };
  document.getElementById("btnWhite").onclick = function(){ toggleCurtain("white"); };
  document.getElementById("btnNotes").onclick = function(){ notes.classList.toggle("open"); };
  document.getElementById("btnFs").onclick = function(){
    if(document.fullscreenElement) document.exitFullscreen();
    else document.documentElement.requestFullscreen && document.documentElement.requestFullscreen();
  };
  document.addEventListener("keydown", function(e){
    var k = e.key;
    if(k==="Escape"){ overview.classList.remove("open"); curtain.className="curtain"; if(laserOn) toggleLaser(); }
    else if(k==="ArrowRight"||k===" "||k==="PageDown"){ e.preventDefault(); go(idx+1); }
    else if(k==="ArrowLeft"||k==="PageUp"){ e.preventDefault(); go(idx-1); }
    else if(k==="Home"){ go(0); }
    else if(k==="End"){ go(slides.length-1); }
    else if(k==="n"||k==="N"){ notes.classList.toggle("open"); }
    else if(k==="o"||k==="O"||k==="g"||k==="G"){ toggleOverview(); }
    else if(k==="l"||k==="L"){ toggleLaser(); }
    else if(k==="b"||k==="B"){ toggleCurtain("black"); }
    else if(k==="w"||k==="W"){ toggleCurtain("white"); }
    else if(k==="f"||k==="F"){ document.getElementById("btnFs").click(); }
  });
  var startX = null;
  frame.addEventListener("touchstart", function(e){ startX = e.touches[0] ? e.touches[0].clientX : null; }, { passive: true });
  frame.addEventListener("touchend", function(e){
    if(startX === null || !e.changedTouches[0]) return;
    var dx = e.changedTouches[0].clientX - startX;
    startX = null;
    if(Math.abs(dx) > 40) go(idx + (dx < 0 ? 1 : -1));
  }, { passive: true });
  render();
})();
</script>
</body>
</html>`;
}

/** Downloads a standalone offline HTML5 presentation file. */
export async function downloadDeckHtml(deck: Deck, fileName: string): Promise<void> {
  const html = deckToStandaloneHtml(deck, fileName);
  const blob = new Blob([html], { type: "text/html;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName.endsWith(".html") ? fileName : `${fileName}.html`;
  a.click();
  URL.revokeObjectURL(url);
}
