"use strict";
const $ = (id) => document.getElementById(id);
const msg = (t, bad) => { $("msg").textContent = t || ""; $("msg").className = bad ? "err" : ""; };

async function api(method, path, body) {
  const r = await fetch("/api/" + path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await r.json().catch(() => ({}));
  if (!r.ok) { const e = new Error((data.error && data.error.message) || "Ошибка"); e.status = r.status; throw e; }
  return data;
}

async function login() {
  const m = /token=([0-9a-f]+)/.exec(location.hash);
  if (m) {
    try { await api("POST", "session", { token: m[1] }); } catch (e) { msg(e.message, true); }
    history.replaceState(null, "", location.pathname);
  }
}

function fillRetention(choices, def) {
  const sel = $("retention");
  if (sel.options.length) return;
  for (const d of choices) {
    const o = document.createElement("option");
    o.value = d;
    o.textContent = d === 0 ? "до перезапуска брокера" : d + " дн.";
    if (d === def) o.selected = true;
    sel.appendChild(o);
  }
}

async function refresh() {
  try {
    const st = await api("GET", "status");
    $("unlock-box").hidden = st.state === "unlocked";
    $("unlocked-box").hidden = st.state !== "unlocked";
    if (st.state === "unlocked") {
      $("until").textContent = st.expires_at ? "Разблокировано до " + new Date(st.expires_at).toLocaleString("ru-RU") : "Разблокировано до перезапуска брокера";
    } else {
      if (!$("server").value) $("server").value = st.server || "";
      if (!$("email").value) $("email").value = st.email || "";
      fillRetention(st.policy.choices, Math.min(7, st.policy.max_retention_days));
    }
    const ap = await api("GET", "approvals");
    $("approvals-box").hidden = ap.approvals.length === 0;
    const ul = $("approvals");
    ul.textContent = "";
    for (const a of ap.approvals) {
      const li = document.createElement("li");
      li.textContent = a.client + " просит «" + a.item + "» (" + a.action + (a.host ? ", " + a.host : "") + "). ";
      for (const [d, t] of [["allow_once", "Один раз"], ["allow_always", "Всегда"], ["deny", "Запретить"]]) {
        const b = document.createElement("button");
        b.type = "button";
        b.textContent = t;
        b.onclick = async () => { try { await api("POST", "approvals/" + a.id, { decision: d }); } catch (e) { msg(e.message, true); } refresh(); };
        li.appendChild(b);
      }
      ul.appendChild(li);
    }
  } catch (e) { msg(e.message, true); }
}

let providers = [];
function askCode(res) {
  providers = res.providers;
  const sel = $("tf-provider");
  sel.textContent = "";
  for (const p of providers) {
    const o = document.createElement("option");
    o.value = p;
    o.textContent = p === "email" ? "Код по почте" : "Приложение-аутентификатор";
    sel.appendChild(o);
  }
  $("tf-form").hidden = false;
  $("unlock-form").hidden = true;
  $("tf-send").hidden = !providers.includes("email");
  msg(res.message, res.retry);
}

$("unlock-form").onsubmit = async (e) => {
  e.preventDefault();
  msg("");
  try {
    const res = await api("POST", "unlock", {
      server: $("server").value, email: $("email").value, password: $("password").value,
      retention_days: Number($("retention").value),
    });
    $("password").value = "";
    if (res.result === "twofactor_required") askCode(res); else { msg(res.warning || ""); refresh(); }
  } catch (err) { $("password").value = ""; msg(err.message, true); }
};
$("tf-form").onsubmit = async (e) => {
  e.preventDefault();
  try {
    const res = await api("POST", "unlock", { twofactor: { provider: $("tf-provider").value, code: $("tf-code").value } });
    $("tf-code").value = "";
    if (res.result === "twofactor_required") askCode(res);
    else { $("tf-form").hidden = true; $("unlock-form").hidden = false; msg(res.warning || ""); refresh(); }
  } catch (err) { msg(err.message, true); }
};
$("tf-send").onclick = async () => { try { await api("POST", "unlock/email", {}); msg("Код отправлен на почту"); } catch (e) { msg(e.message, true); } };
$("lock-btn").onclick = async () => { try { await api("POST", "lock", {}); } catch (e) { msg(e.message, true); } refresh(); };

login().then(() => { refresh(); setInterval(refresh, 4000); });
