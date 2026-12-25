/** Offline standalone HTML5 interactive presentation exporter (zero external URLs). */
import type { Deck } from "../../lib/office-types";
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

/** Converts a Deck into a self-contained single-file HTML5 slide deck. */
export function deckToStandaloneHtml(deck: Deck, title?: string): string {
  const theme = THEMES.find((t) => t.id === deck.theme) ?? THEMES[0];
  const visible = deck.slides.filter((s) => !s.hidden);
  const slides = visible.length > 0 ? visible : deck.slides;
  const widthPt = deck.size?.widthPt || 960;
  const heightPt = deck.size?.heightPt || 540;
  const docTitle = escapeHtml((title || deck.title || "Presentation").trim());

  const slideData = slides.map((slide) => {
    const withBg = slide.background ? slide : { ...slide, background: theme?.background ?? "#ffffff" };
    return {
      svg: slideToSvg(withBg, widthPt, heightPt),
      notes: slide.notes ?? "",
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
  .stage{flex:1;display:flex;align-items:center;justify-content:center;padding:16px;min-height:0}
  .frame{width:100%;max-width:1280px;max-height:100%;aspect-ratio:${widthPt}/${heightPt};box-shadow:0 20px 60px rgba(0,0,0,.55);border-radius:6px;overflow:hidden;background:#fff}
  .frame svg{width:100%;height:100%;display:block}
  .notes{background:#1e293b;border-top:1px solid #334155;padding:10px 18px;font-size:14px;line-height:1.45;max-height:24vh;overflow:auto;display:none}
  .notes.open{display:block}
  .bar{display:flex;align-items:center;gap:10px;padding:8px 16px;background:#020617;border-top:1px solid #1e293b}
  .bar button{background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:6px;padding:5px 12px;cursor:pointer;font-size:13px}
  .bar button:hover{background:#334155}
  .prog{flex:1;height:4px;background:#1e293b;border-radius:99px;overflow:hidden}
  .prog>div{height:100%;background:#38bdf8;transition:width .18s ease}
  .count{font-variant-numeric:tabular-nums;font-size:13px;color:#cbd5e1;min-width:54px;text-align:center}
</style>
</head>
<body>
<div class="stage"><div class="frame" id="frame"></div></div>
<aside class="notes" id="notes"></aside>
<footer class="bar">
  <button type="button" id="prev">&#9664;</button>
  <span class="count" id="count"></span>
  <button type="button" id="next">&#9654;</button>
  <div class="prog"><div id="fill"></div></div>
  <button type="button" id="btnNotes">Notes (N)</button>
  <button type="button" id="btnFs">Fullscreen (F)</button>
</footer>
<script>
(function(){
  var slides = ${payload};
  var idx = 0;
  var frame = document.getElementById("frame");
  var notes = document.getElementById("notes");
  var count = document.getElementById("count");
  var fill = document.getElementById("fill");
  function render(){
    if(!slides.length){ frame.innerHTML=""; count.textContent="0 / 0"; fill.style.width="0%"; return; }
    var s = slides[idx];
    frame.innerHTML = s.svg;
    notes.textContent = s.notes || "(No speaker notes)";
    count.textContent = (idx + 1) + " / " + slides.length;
    fill.style.width = (((idx + 1) / slides.length) * 100) + "%";
  }
  function go(n){ if(!slides.length) return; idx = Math.max(0, Math.min(slides.length - 1, n)); render(); }
  document.getElementById("prev").onclick = function(){ go(idx - 1); };
  document.getElementById("next").onclick = function(){ go(idx + 1); };
  document.getElementById("btnNotes").onclick = function(){ notes.classList.toggle("open"); };
  document.getElementById("btnFs").onclick = function(){
    if(document.fullscreenElement) document.exitFullscreen();
    else document.documentElement.requestFullscreen && document.documentElement.requestFullscreen();
  };
  document.addEventListener("keydown", function(e){
    if(e.key==="ArrowRight"||e.key===" "||e.key==="PageDown"){ e.preventDefault(); go(idx+1); }
    else if(e.key==="ArrowLeft"||e.key==="PageUp"){ e.preventDefault(); go(idx-1); }
    else if(e.key==="Home"){ go(0); }
    else if(e.key==="End"){ go(slides.length-1); }
    else if(e.key==="n"||e.key==="N"){ notes.classList.toggle("open"); }
    else if(e.key==="f"||e.key==="F"){ document.getElementById("btnFs").click(); }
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
