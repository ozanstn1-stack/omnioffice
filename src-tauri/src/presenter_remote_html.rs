//! Self-contained zero-install mobile HTML5 presenter remote (zero external URLs).
//!
//! Security notes:
//! - Reads the 128-bit session token from `?t=<token>` into memory and
//!   immediately strips it from the browser URL bar via `history.replaceState`.
//! - Sends `X-Presenter-Token` on every API request.
//! - Uses `textContent` exclusively for dynamic data (never `innerHTML`).

pub(crate) const REMOTE_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
<title>OmniOffice Presenter Remote</title>
<style>
  *{box-sizing:border-box;margin:0;padding:0;-webkit-tap-highlight-color:transparent}
  body{background:#020617;color:#f8fafc;font-family:system-ui,-apple-system,sans-serif;min-height:100vh;display:flex;flex-direction:column;padding:14px;gap:12px;touch-action:pan-y}
  header{display:flex;align-items:center;justify-content:space-between;gap:8px}
  .badge{font-size:12px;font-weight:600;color:#38bdf8;background:#0f172a;border:1px solid #1e293b;border-radius:999px;padding:4px 10px}
  .clock{font-variant-numeric:tabular-nums;font-size:16px;font-weight:700;color:#e2e8f0}
  .meta{background:#0f172a;border:1px solid #1e293b;border-radius:12px;padding:10px 12px;display:flex;align-items:center;justify-content:space-between;gap:10px}
  .title{font-size:14px;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .count{font-variant-numeric:tabular-nums;font-size:18px;font-weight:700;color:#38bdf8;flex-shrink:0}
  .notes-box{flex:1;min-height:140px;max-height:36vh;overflow:auto;background:#0f172a;border:1px solid #1e293b;border-radius:12px;padding:12px;line-height:1.5;color:#e2e8f0;white-space:pre-wrap}
  .notes-bar{display:flex;align-items:center;justify-content:space-between;gap:6px;margin-bottom:6px}
  .notes-bar span{font-size:11px;text-transform:uppercase;letter-spacing:.06em;color:#94a3b8}
  .nav{display:grid;grid-template-columns:1fr 1.35fr;gap:12px}
  button{background:#1e293b;color:#f8fafc;border:1px solid #334155;border-radius:14px;padding:12px;font-size:15px;font-weight:600;cursor:pointer}
  button:active{transform:scale(.97);background:#334155}
  .btn-big{padding:28px 16px;font-size:20px;border-radius:18px}
  .btn-next{background:#0284c7;border-color:#38bdf8}
  .btn-next:active{background:#0369a1}
  .btn-sm{padding:5px 10px;font-size:12px;border-radius:8px}
  .btn-on{background:#38bdf8;color:#020617;border-color:#7dd3fc}
  .btn-danger{background:#450a0a;border-color:#991b1b;color:#fecaca}
  .tools{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}
  .jump{display:flex;gap:8px;align-items:center}
  .jump select{flex:1;background:#0f172a;color:#f8fafc;border:1px solid #334155;border-radius:10px;padding:10px;font-size:14px}
  .status{font-size:12px;color:#94a3b8;text-align:center;min-height:16px}
  .status.err{color:#fca5a5}
</style>
</head>
<body>
  <header>
    <span class="badge" id="stateBadge">Live</span>
    <span class="clock" id="clock">00:00</span>
  </header>
  <div class="meta">
    <div class="title" id="deckTitle">OmniOffice</div>
    <div class="count" id="counter">1 / 1</div>
  </div>
  <section class="notes-box" id="notesBox">
    <div class="notes-bar">
      <span>Speaker notes</span>
      <div>
        <button type="button" class="btn-sm" id="fontDown">A-</button>
        <button type="button" class="btn-sm" id="fontUp">A+</button>
      </div>
    </div>
    <div id="notesText"></div>
  </section>
  <div class="nav">
    <button type="button" class="btn-big" id="btnPrev">&#9664; Prev</button>
    <button type="button" class="btn-big btn-next" id="btnNext">Next &#9654;</button>
  </div>
  <div class="tools">
    <button type="button" id="btnBlack">Black (B)</button>
    <button type="button" id="btnWhite">White (W)</button>
    <button type="button" class="btn-danger" id="btnExit">Exit</button>
  </div>
  <div class="jump">
    <select id="slideSelect" aria-label="Jump to slide"></select>
  </div>
  <div class="status" id="status">Connected</div>
<script>
(function () {
  var params = new URLSearchParams(location.search);
  var token = params.get("t") || "";
  if (token && history.replaceState) {
    history.replaceState(null, "", "/");
  }
  var headers = { "X-Presenter-Token": token };
  var stateBadge = document.getElementById("stateBadge");
  var clockEl = document.getElementById("clock");
  var deckTitle = document.getElementById("deckTitle");
  var counter = document.getElementById("counter");
  var notesText = document.getElementById("notesText");
  var btnBlack = document.getElementById("btnBlack");
  var btnWhite = document.getElementById("btnWhite");
  var slideSelect = document.getElementById("slideSelect");
  var statusEl = document.getElementById("status");
  var notesSize = 15;
  var currentShade = "none";
  var lastTotal = 0;

  function fmtClock(ms) {
    var total = Math.max(0, Math.floor((ms || 0) / 1000));
    var m = Math.floor(total / 60);
    var s = total % 60;
    return (m < 10 ? "0" : "") + m + ":" + (s < 10 ? "0" : "") + s;
  }

  function applyState(st) {
    var total = Math.max(1, Number(st.totalSlides) || 1);
    var idx = Math.max(0, Math.min(total - 1, Number(st.slideIndex) || 0));
    deckTitle.textContent = st.title || "OmniOffice";
    counter.textContent = (idx + 1) + " / " + total;
    notesText.textContent = st.notes || "—";
    notesText.style.fontSize = notesSize + "px";
    clockEl.textContent = fmtClock(st.elapsedMs);
    currentShade = st.shade || "none";
    btnBlack.classList.toggle("btn-on", currentShade === "black");
    btnWhite.classList.toggle("btn-on", currentShade === "white");
    stateBadge.textContent = st.active ? "Presenting" : "Ready";
    if (lastTotal !== total) {
      lastTotal = total;
      while (slideSelect.firstChild) slideSelect.removeChild(slideSelect.firstChild);
      for (var i = 0; i < total; i += 1) {
        var opt = document.createElement("option");
        opt.value = String(i);
        opt.textContent = "Slide " + (i + 1);
        slideSelect.appendChild(opt);
      }
    }
    slideSelect.value = String(idx);
    statusEl.textContent = "Connected";
    statusEl.classList.remove("err");
  }

  function poll() {
    if (!token) {
      statusEl.textContent = "Missing session token";
      statusEl.classList.add("err");
      return;
    }
    fetch("/api/state", { headers: headers, cache: "no-store" })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        return res.json();
      })
      .then(applyState)
      .catch(function (err) {
        statusEl.textContent = "Disconnected: " + (err && err.message ? err.message : "error");
        statusEl.classList.add("err");
      });
  }

  function send(action, slideIndex) {
    var payload = { action: action };
    if (typeof slideIndex === "number") payload.slideIndex = slideIndex;
    fetch("/api/action", {
      method: "POST",
      headers: { "X-Presenter-Token": token, "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        setTimeout(poll, 120);
      })
      .catch(function (err) {
        statusEl.textContent = "Action failed: " + (err && err.message ? err.message : "error");
        statusEl.classList.add("err");
      });
  }

  document.getElementById("btnPrev").addEventListener("click", function () { send("prev"); });
  document.getElementById("btnNext").addEventListener("click", function () { send("next"); });
  btnBlack.addEventListener("click", function () {
    send(currentShade === "black" ? "clearShade" : "blackout");
  });
  btnWhite.addEventListener("click", function () {
    send(currentShade === "white" ? "clearShade" : "whiteout");
  });
  document.getElementById("btnExit").addEventListener("click", function () { send("exit"); });
  document.getElementById("fontDown").addEventListener("click", function () {
    notesSize = Math.max(12, notesSize - 2);
    notesText.style.fontSize = notesSize + "px";
  });
  document.getElementById("fontUp").addEventListener("click", function () {
    notesSize = Math.min(28, notesSize + 2);
    notesText.style.fontSize = notesSize + "px";
  });
  slideSelect.addEventListener("change", function () {
    send("goto", Number(slideSelect.value));
  });

  var touchStartX = null;
  document.body.addEventListener("touchstart", function (e) {
    if (e.touches && e.touches.length === 1) touchStartX = e.touches[0].clientX;
  }, { passive: true });
  document.body.addEventListener("touchend", function (e) {
    if (touchStartX === null || !e.changedTouches || !e.changedTouches.length) return;
    var dx = e.changedTouches[0].clientX - touchStartX;
    touchStartX = null;
    if (Math.abs(dx) > 60) send(dx < 0 ? "next" : "prev");
  }, { passive: true });

  poll();
  setInterval(poll, 1000);
})();
</script>
</body>
</html>
"#;
