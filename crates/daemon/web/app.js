"use strict";
// The stub page of a build without the real window: English, plus Russian; the language is the one the daemon
// reports (`language_effective`), else the one of the browser.
const TEXTS = {
  en: {
    title: "Vaultwarden MCP Broker is running", unlockTitle: "Unlock the vault", server: "Vaultwarden server",
    email: "E-mail", password: "Vault password", retention: "Password retention period", unlock: "Unlock",
    method: "Verification method", code: "Code", sendCode: "Send the code by e-mail", confirm: "Confirm",
    unlockedTitle: "The vault is unlocked", lock: "Lock now", approvalsTitle: "Requests",
    error: "Error", untilRestart: "until the broker restarts", days: (n) => n + (n === 1 ? " day" : " days"),
    unlockedUntil: "Unlocked until ", unlockedUntilRestart: "Unlocked until the broker restarts",
    asks: " asks for ", once: "Allow once", always: "Always allow", deny: "Deny",
    byEmail: "Code by e-mail", byApp: "Authenticator app", codeSent: "The code was sent by e-mail",
  },
  ru: {
    title: "Vaultwarden MCP Broker работает", unlockTitle: "Разблокировать хранилище", server: "Сервер Vaultwarden",
    email: "Почта", password: "Пароль от хранилища", retention: "Срок хранения пароля", unlock: "Разблокировать",
    method: "Способ подтверждения", code: "Код", sendCode: "Отправить код на почту", confirm: "Подтвердить",
    unlockedTitle: "Хранилище разблокировано", lock: "Заблокировать сейчас", approvalsTitle: "Запросы на подтверждение",
    error: "Ошибка", untilRestart: "до перезапуска брокера", days: (n) => n + " дн.",
    unlockedUntil: "Разблокировано до ", unlockedUntilRestart: "Разблокировано до перезапуска брокера",
    asks: " просит ", once: "Разрешить один раз", always: "Разрешать всегда", deny: "Запретить",
    byEmail: "Код по почте", byApp: "Приложение-аутентификатор", codeSent: "Код отправлен на почту",
  },
};
let lang = ((navigator.language || "en").slice(0, 2) === "ru") ? "ru" : "en";
const tx = (k) => TEXTS[lang][k];
function applyLanguage(id) {
  lang = String(id || "").slice(0, 2) === "ru" ? "ru" : (id ? "en" : lang);
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll("[data-t]")) el.textContent = tx(el.dataset.t);
}
const $ = (id) => document.getElementById(id);
const msg = (t, bad) => { $("msg").textContent = t || ""; $("msg").className = bad ? "err" : ""; };

async function api(method, path, body) {
  const r = await fetch("/api/" + path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await r.json().catch(() => ({}));
  if (!r.ok) { const e = new Error((data.error && data.error.message) || tx("error")); e.status = r.status; throw e; }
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
    o.textContent = d === 0 ? tx("untilRestart") : tx("days")(d);
    if (d === def) o.selected = true;
    sel.appendChild(o);
  }
}

async function refresh() {
  try {
    const st = await api("GET", "status");
    applyLanguage(st.language_effective);
    $("unlock-box").hidden = st.state === "unlocked";
    $("unlocked-box").hidden = st.state !== "unlocked";
    if (st.state === "unlocked") {
      $("until").textContent = st.expires_at ? tx("unlockedUntil") + new Date(st.expires_at).toLocaleString(lang === "ru" ? "ru-RU" : "en-GB") : tx("unlockedUntilRestart");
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
      li.textContent = a.client + tx("asks") + "“" + a.item + "” (" + a.action + (a.host ? ", " + a.host : "") + "). ";
      for (const [d, t] of [["allow_once", tx("once")], ["allow_always", tx("always")], ["deny", tx("deny")]]) {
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
    o.textContent = p === "email" ? tx("byEmail") : tx("byApp");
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
$("tf-send").onclick = async () => { try { await api("POST", "unlock/email", {}); msg(tx("codeSent")); } catch (e) { msg(e.message, true); } };
$("lock-btn").onclick = async () => { try { await api("POST", "lock", {}); } catch (e) { msg(e.message, true); } refresh(); };

applyLanguage();
login().then(() => { refresh(); setInterval(refresh, 4000); });
