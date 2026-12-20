<script setup>
import { computed, nextTick, onMounted, reactive, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import ITEMS_I18N from "./data/items_i18n.json";
import UI, { LANGS } from "./i18n.js";

const LANG_KEY = "pal.saveeditor.lang";
const DIRS_KEY = "pal.saveeditor.dirs";
const ALIAS_KEY = "pal.saveeditor.alias";

/* ---------------- 界面语言 ---------------- */
function detectLang() {
  const raw = (navigator.languages && navigator.languages[0]) || navigator.language || "en";
  const n = String(raw).toLowerCase();
  if (n.startsWith("zh")) return /(tw|hk|mo|hant)/.test(n) ? "zh-Hant" : "zh-Hans";
  const base = n.split("-")[0];
  const hit =
    LANGS.find(([c]) => c.toLowerCase() === n) ||
    LANGS.find(([c]) => c.toLowerCase().split("-")[0] === base);
  return hit ? hit[0] : "en";
}
const lang = ref(localStorage.getItem(LANG_KEY) || detectLang());
watch(lang, (v) => localStorage.setItem(LANG_KEY, v));

function t(key, params) {
  const dict = UI[lang.value] || UI.en;
  let s = dict[key];
  if (s === undefined) s = UI.en[key];
  if (s === undefined) s = key;
  if (params) {
    for (const k in params) s = s.split(`{${k}}`).join(String(params[k]));
  }
  return s;
}

/* ---------------- 物品名（16 种游戏语言，回退 en -> zh-Hans -> 原 ID） ---------------- */
const NAME_TABLES = {};
function nameTable(code) {
  if (NAME_TABLES[code]) return NAME_TABLES[code];
  const src = ITEMS_I18N[code] || {};
  const low = {};
  for (const [k, v] of Object.entries(src)) {
    const lk = k.toLowerCase();
    if (!(lk in low)) low[lk] = v;
  }
  NAME_TABLES[code] = { src, low };
  return NAME_TABLES[code];
}
function itemName(id) {
  const key = String(id);
  const lower = key.toLowerCase();
  for (const code of [lang.value, "en", "zh-Hans"]) {
    const tbl = nameTable(code);
    const v = tbl.src[key] || tbl.low[lower];
    if (v) return v;
  }
  return "";
}

/* ---------------- 容器名（后端返回中文标签，显示时本地化） ---------------- */
const CONT_KEYS = {
  背包: "bag",
  丢弃栏: "drop",
  关键物品: "key",
  武器栏: "weapon",
  护甲栏: "armor",
  食物栏: "food",
  帕鲁终端仓库: "storage",
  其它容器: "other",
};
function contLabel(l) {
  const k = CONT_KEYS[l];
  return k ? t(k) : l;
}
function playerCell(p) {
  return p === "其它容器" ? t("other") : p;
}
function worldMetaStr(w) {
  let s = t("worldMeta", { host: w.host, level: w.level, day: w.day });
  if (w.players > 1) s += t("playersN", { n: w.players });
  return s;
}

// 用户手选的路径可能带 / 或重复分隔符，统一成小写反斜杠形式再比较
function normPath(p) {
  return String(p || "")
    .replace(/\//g, "\\")
    .replace(/\\+/g, "\\")
    .replace(/\\$/, "")
    .toLowerCase();
}

const worlds = ref([]);
const currentDir = ref("");
const meta = ref(null);
const items = ref([]);
const search = ref("");
const playerFilter = ref("全部");
const showWorld = ref(false);
const limit = ref(500);
const seleted = ref({});
const pending = ref({});
const loading = ref(false);
const saving = ref(false);
const gameRunning = ref(false);
const bulkValue = ref(9999);
const toast = reactive({ text: "", type: "", show: false });
const scanWarnings = ref([]);
const extraDirs = ref([]);
const dirErrors = ref([]);

let toastTimer = null;
function say(text, type = "info") {
  toast.text = text;
  toast.type = type;
  toast.show = true;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toast.show = false), 4200);
}

/* ---------------- 存档目录 ---------------- */
function loadDirs() {
  try {
    const raw = localStorage.getItem(DIRS_KEY);
    extraDirs.value = raw ? JSON.parse(raw) : [];
  } catch {
    extraDirs.value = [];
  }
}
function saveDirs() {
  localStorage.setItem(DIRS_KEY, JSON.stringify(extraDirs.value));
}

/* ---------------- 存档备注名（只存本地，不改游戏文件） ---------------- */
const aliases = ref({});
const editingDir = ref("");
const editText = ref("");

function loadAliases() {
  try {
    const raw = localStorage.getItem(ALIAS_KEY);
    aliases.value = raw ? JSON.parse(raw) : {};
  } catch {
    aliases.value = {};
  }
}
function saveAliases() {
  localStorage.setItem(ALIAS_KEY, JSON.stringify(aliases.value));
}
function aliasOf(w) {
  if (!w || !w.dir) return "";
  return aliases.value[normPath(w.dir)] || "";
}
async function startRename(w) {
  if (!w || !w.dir) return;
  editingDir.value = normPath(w.dir);
  editText.value = aliasOf(w) || w.world || "";
  await nextTick();
  const el = document.querySelector(".w-rename");
  if (el) {
    el.focus();
    el.select();
  }
}
function commitRename(w) {
  if (!w || !w.dir) return;
  const key = normPath(w.dir);
  const text = String(editText.value || "").trim();
  const next = { ...aliases.value };
  // 留空或写回原名 = 取消备注
  if (!text || text === w.world) delete next[key];
  else next[key] = text;
  aliases.value = next;
  saveAliases();
  editingDir.value = "";
  say(text && text !== w.world ? t("renamed", { t: text }) : t("renamedReset"), "ok");
}
function cancelRename() {
  editingDir.value = "";
}
function renameCurrent() {
  const w = worlds.value.find((x) => x.dir === currentDir.value) || meta.value;
  if (w) startRename(w);
}

async function loadWorlds(keepSelection = true) {
  try {
    const base = await invoke("list_worlds");
    const all = [...base];
    const seen = new Set(base.map((w) => normPath(w.dir)));
    dirErrors.value = [];
    for (const d of extraDirs.value) {
      try {
        const more = await invoke("scan_dir", { path: d });
        for (const w of more) {
          const k = normPath(w.dir);
          if (seen.has(k)) continue; // 默认路径里的存档不重复显示
          seen.add(k);
          all.push({ ...w, custom: true, source: d });
        }
      } catch (e) {
        dirErrors.value.push(`${d}：${e}`);
      }
    }
    all.sort((a, b) => b.mtime - a.mtime);
    worlds.value = all;
    if (!currentDir.value && all.length) await pick(all[0]);
    else if (keepSelection) {
      const still = all.find((w) => w.dir === currentDir.value);
      if (!still && all.length) await pick(all[0]);
    }
  } catch (e) {
    say(t("listFail", { e }), "err");
  }
}

async function addDir() {
  try {
    const path = await invoke("pick_dir");
    if (!path) return;
    if (extraDirs.value.includes(path)) return say(t("dirAlready"), "warn");
    await invoke("scan_dir", { path }); // 先确认里面确实有存档
    extraDirs.value = [...extraDirs.value, path];
    saveDirs();
    await loadWorlds();
    const n = worlds.value.filter((w) => w.custom && w.source === path).length;
    say(n ? t("addedSaves", { n }) : t("alreadyInList"), n ? "ok" : "info");
  } catch (e) {
    say(t("addFail", { e }), "err");
  }
}

async function removeDir(w) {
  const src = w.source || w.dir;
  const target = normPath(src);
  extraDirs.value = extraDirs.value.filter((d) => normPath(d) !== target && !normPath(w.dir).startsWith(normPath(d)));
  saveDirs();
  if (currentDir.value === w.dir) currentDir.value = "";
  await loadWorlds(false);
  say(t("removed"), "ok");
}

async function openFolder(w) {
  try {
    await invoke("reveal", { path: (w || meta.value || {}).dir || currentDir.value });
  } catch (e) {
    say(t("openFail", { e }), "err");
  }
}

/* ---------------- 读取 / 保存 ---------------- */
async function pick(w) {
  currentDir.value = w.dir;
  meta.value = w;
  await reload();
}

async function reload() {
  if (!currentDir.value) return;
  loading.value = true;
  items.value = [];
  seleted.value = {};
  pending.value = {};
  try {
    const data = await invoke("load_items", { dir: currentDir.value });
    items.value = data.items;
    const cur = worlds.value.find((w) => w.dir === currentDir.value) || {};
    meta.value = { ...cur, ...data.meta, custom: cur.custom, source: cur.source };
    gameRunning.value = !!data.game_running;
    scanWarnings.value = data.warnings || [];
    // 联机世界里还有别人的存档，默认只看主机玩家自己的物品
    const host = data.meta.host;
    playerFilter.value =
      host && data.items.some((i) => i.player === host) ? host : "全部";
    limit.value = 500;
    const others = [...new Set(data.items.map((i) => i.player))].filter(
      (p) => p !== "其它容器" && p !== host,
    );
    say(
      others.length
        ? t("loadedNOthers", { n: data.items.length, others: others.join("、") })
        : t("loadedN", { n: data.items.length }),
      "ok",
    );
  } catch (e) {
    say(t("loadFail", { e }), "err");
  } finally {
    loading.value = false;
  }
}

const players = computed(() => {
  const s = new Set();
  for (const it of items.value) s.add(it.player);
  return ["全部", ...Array.from(s).filter((x) => x !== "其它容器"), "其它容器"];
});

function playerLabel(p) {
  if (p === "全部") return t("allPlayers");
  if (p === "其它容器") return t("other");
  if (meta.value && p === meta.value.host) return t("hostTag", { p });
  return p;
}

const filtered = computed(() => {
  const kw = search.value.trim().toLowerCase();
  return items.value.filter((it) => {
    if (!showWorld.value && it.player === "其它容器") return false;
    if (playerFilter.value !== "全部" && it.player !== playerFilter.value) return false;
    if (kw) {
      const nm = itemName(it.static_id);
      if (
        !it.static_id.toLowerCase().includes(kw) &&
        !nm.includes(search.value.trim()) &&
        !nm.toLowerCase().includes(kw) &&
        !contLabel(it.container_label).toLowerCase().includes(kw)
      )
        return false;
    }
    return true;
  });
});

const visible = computed(() => filtered.value.slice(0, limit.value));

function cur(it) {
  return pending.value[it.offset] ?? it.count;
}

function toggle(it) {
  const s = { ...seleted.value };
  if (s[it.offset]) delete s[it.offset];
  else s[it.offset] = true;
  seleted.value = s;
}

const selCount = computed(() => Object.keys(seleted.value).length);
const changedCount = computed(() => Object.keys(pending.value).length);
const selectedItems = computed(() => filtered.value.filter((it) => seleted.value[it.offset]));

function onEdit(it, ev) {
  let n = parseInt(ev.target.value, 10);
  if (isNaN(n) || n < 0) {
    ev.target.value = cur(it);
    return;
  }
  if (n > 999999) n = 999999;
  const p = { ...pending.value };
  if (n === it.count) delete p[it.offset];
  else p[it.offset] = n;
  pending.value = p;
  ev.target.value = n;
}

function bulkSet() {
  const n = parseInt(bulkValue.value, 10);
  if (isNaN(n) || n < 0) return say(t("badCount"), "err");
  const p = { ...pending.value };
  for (const it of selectedItems.value) {
    if (n === it.count) delete p[it.offset];
    else p[it.offset] = n;
  }
  pending.value = p;
}

function bulkMax() {
  bulkValue.value = 9999;
  bulkSet();
}

function clearSel() {
  seleted.value = {};
}

function revertAll() {
  pending.value = {};
  say(t("reverted"));
}

async function save() {
  const changed = items.value
    .filter((it) => pending.value[it.offset] !== undefined)
    .map((it) => ({
      offset: it.offset,
      old_count: it.count,
      static_id: it.static_id,
      new_count: pending.value[it.offset],
    }));
  if (!changed.length) return say(t("noChanges"), "warn");
  if (gameRunning.value) say(t("gameWarn"), "warn");
  saving.value = true;
  try {
    const res = await invoke("save_world", { dir: currentDir.value, edits: changed });
    say(t("savedN", { n: res.changed, path: res.backup }), "ok");
    await reload();
  } catch (e) {
    say(t("saveFail", { e }), "err");
  } finally {
    saving.value = false;
  }
}

/* ---------------- 显示辅助 ---------------- */
const pad = (n) => String(n).padStart(2, "0");
function fmtTime(sec) {
  if (!sec) return t("unknown");
  const d = new Date(sec * 1000);
  const now = new Date();
  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  const hhmm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (sameDay) return t("today", { t: hhmm });
  const y = new Date(now.getTime() - 86400000);
  if (d.toDateString() === y.toDateString()) return t("yesterday", { t: hhmm });
  return `${d.getMonth() + 1}-${pad(d.getDate())} ${hhmm}`;
}
function fmtSize(b) {
  if (!b) return "";
  if (b > 1024 * 1024) return `${(b / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.round(b / 1024)} KB`;
}
function shortId(w) {
  if (!w || !w.id) return "";
  const s = w.id.replace(/[^0-9A-Za-z]/g, "");
  // Steam 存档的文件夹名是 32 位 GUID；非 Steam（自己拷出来的目录）就显示目录名
  if (/^[0-9a-fA-F]{32}$/.test(s)) return s.slice(0, 8).toUpperCase();
  return w.id.length > 10 ? w.id.slice(0, 10) + "…" : w.id;
}

function copyId() {
  const v = (meta.value && meta.value.id) || "";
  if (!v) return;
  const ta = document.createElement("textarea");
  ta.value = v;
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  }
  document.body.removeChild(ta);
  say(ok ? t("copiedId", { v }) : t("saveIdIs", { v }), ok ? "ok" : "info");
}

onMounted(async () => {
  loadDirs();
  loadAliases();
  await loadWorlds(false);
});
</script>

<template>
  <div class="app">
    <aside class="side">
      <div class="brand">
        <div class="logo">P</div>
        <div>
          <div class="brand-name">{{ t("appName") }}</div>
          <div class="brand-sub">PALWORLD SAVE EDITOR</div>
        </div>
      </div>

      <div class="side-label">{{ t("saveList") }}</div>
      <div class="worlds">
        <div
          v-for="w in worlds"
          :key="w.dir"
          class="world"
          :class="{ active: w.dir === currentDir }"
          :title="w.dir"
          role="button"
          tabindex="0"
          @click="pick(w)"
          @keydown.enter="pick(w)"
        >
          <div class="w-top">
            <input
              v-if="editingDir === normPath(w.dir)"
              class="w-rename"
              v-model="editText"
              maxlength="24"
              @click.stop
              @keydown.enter.stop.prevent="commitRename(w)"
              @keydown.esc.stop="cancelRename"
              @blur="commitRename(w)"
            />
            <template v-else>
              <span
                class="w-name"
                :title="t('renameTip', { w: w.world })"
                @dblclick.stop="startRename(w)"
                >{{ aliasOf(w) || w.world }}</span
              >
            </template>
            <span v-if="w.custom" class="tag">{{ t("custom") }}</span>
          </div>
          <div class="w-sub" v-if="aliasOf(w) && editingDir !== normPath(w.dir)">
            {{ t("origName", { w: w.world }) }}
          </div>
          <div class="w-meta">{{ worldMetaStr(w) }}</div>
          <div class="w-id">
            <span class="id-chip">{{ shortId(w) }}</span>
            <span class="w-time">{{ fmtTime(w.mtime) }}</span>
            <span v-if="w.size" class="w-time">{{ fmtSize(w.size) }}</span>
          </div>
          <span
            v-if="w.custom"
            class="w-remove"
            :title="t('removeTip')"
            @click.stop="removeDir(w)"
            >✕</span
          >
        </div>
        <div v-if="!worlds.length" class="empty">
          {{ t("noSaves") }}<br />
          <span class="hint">{{ t("defaultPath") }}<br />{{ t("addHint") }}</span>
        </div>
      </div>

      <div class="side-actions">
        <button class="small" @click="addDir">{{ t("addDir") }}</button>
        <button class="small ghost" @click="loadWorlds(true)">{{ t("refresh") }}</button>
      </div>
      <div class="dir-err" v-if="dirErrors.length">
        <div v-for="(e, i) in dirErrors" :key="i">{{ e }}</div>
      </div>
      <div class="lang-row">
        <span>{{ t("langLabel") }}</span>
        <select v-model="lang" class="lang-select">
          <option v-for="[code, label] in LANGS" :key="code" :value="code">{{ label }}</option>
        </select>
      </div>
      <div class="side-foot">{{ t("footNote") }}</div>
    </aside>

    <main class="main">
      <header class="top">
        <div class="titles">
          <div class="title">
            {{ (meta && (aliasOf(meta) || meta.world)) || t("noSave") }}
          </div>
          <div class="meta" v-if="meta">
            <span class="meta-item" v-if="aliasOf(meta)">{{ t("inGameName", { w: meta.world }) }}</span>
            <span class="meta-item">{{ worldMetaStr(meta) }}</span>
            <span class="meta-item">
              {{ t("saveId") }}
              <span class="id-chip big" :title="meta.id" @click="copyId">{{ meta.id }}</span>
            </span>
            <span class="meta-item">{{ t("lastSaved", { t: fmtTime(meta.mtime) }) }}</span>
            <span class="meta-item">{{ t("nItems", { n: items.length }) }}</span>
          </div>
        </div>
        <div class="actions">
          <span v-if="gameRunning" class="badge warn">{{ t("gameRunning") }}</span>
          <button class="small ghost" @click="renameCurrent" :disabled="!currentDir">{{ t("rename") }}</button>
          <button class="small ghost" @click="openFolder(meta)" :disabled="!currentDir">{{ t("openFolder") }}</button>
          <button @click="reload" :disabled="!currentDir || loading">{{ t("reload") }}</button>
          <button class="ghost" @click="revertAll" :disabled="!changedCount">{{ t("revert") }}</button>
          <button class="primary" @click="save" :disabled="!changedCount || saving">
            {{ saving ? t("saving") : changedCount ? t("saveChangesN", { n: changedCount }) : t("saveChanges") }}
          </button>
        </div>
      </header>

      <div class="toolbar">
        <input
          class="search"
          type="text"
          v-model="search"
          :placeholder="t('searchPh')"
        />
        <select v-model="playerFilter">
          <option v-for="p in players" :key="p" :value="p">{{ playerLabel(p) }}</option>
        </select>
        <label class="check">
          <input type="checkbox" v-model="showWorld" /> {{ t("showWorld") }}
        </label>
        <div class="grow"></div>
        <div class="stat">{{ t("nRows", { n: filtered.length }) }}</div>
      </div>

      <div class="batch" v-if="selCount">
        <span>{{ t("selectedN", { n: selCount }) }}</span>
        <input type="number" v-model="bulkValue" class="bulk-input" />
        <button class="small" @click="bulkSet">{{ t("applyCount") }}</button>
        <button class="small" @click="bulkMax">{{ t("setMax") }}</button>
        <button class="small ghost" @click="clearSel">{{ t("clearSel") }}</button>
      </div>

      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th class="c w-check"></th>
              <th class="w-player">{{ t("thPlayer") }}</th>
              <th class="w-cont">{{ t("thContainer") }}</th>
              <th>{{ t("thItem") }}</th>
              <th class="w-num">{{ t("thCount") }}</th>
              <th class="c w-slot">{{ t("thSlot") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="it in visible"
              :key="it.offset"
              :class="{ sel: seleted[it.offset], dirty: pending[it.offset] !== undefined }"
            >
              <td class="c">
                <input type="checkbox" :checked="!!seleted[it.offset]" @change="toggle(it)" />
              </td>
              <td class="dim">{{ playerCell(it.player) }}</td>
              <td class="dim">{{ contLabel(it.container_label) }}</td>
              <td class="item">
                <span class="zh">{{ itemName(it.static_id) || it.static_id }}</span>
                <span v-if="itemName(it.static_id)" class="sid">{{ it.static_id }}</span>
              </td>
              <td class="num">
                <input class="num-input" type="number" :value="cur(it)" @change="onEdit(it, $event)" />
              </td>
              <td class="c dim">{{ it.slot }}</td>
            </tr>
          </tbody>
        </table>

        <div class="placeholder" v-if="loading">{{ t("parsing") }}</div>
        <div class="placeholder" v-else-if="!items.length">{{ t("pickHint") }}</div>

        <div class="more" v-if="filtered.length > limit">
          {{ t("moreRows", { limit, total: filtered.length }) }}
          <button class="small" @click="limit += 1000">{{ t("showMore") }}</button>
        </div>
      </div>

      <div class="warns" v-if="scanWarnings.length">
        <div v-for="(w, i) in scanWarnings" :key="i">{{ w }}</div>
      </div>
    </main>

    <div class="toast" :class="[toast.type, { show: toast.show }]">{{ toast.text }}</div>
  </div>
</template>

<style scoped>
.app {
  display: flex;
  height: 100%;
}

/* ---------- 侧栏 ---------- */
.side {
  width: 300px;
  flex: 0 0 300px;
  background: var(--bg2);
  border-right: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  padding: 16px 14px;
  gap: 10px;
}
.brand {
  display: flex;
  align-items: center;
  gap: 10px;
}
.logo {
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: linear-gradient(135deg, #ff8a3d, #e35d1f);
  color: #1a1206;
  font-weight: 800;
  font-size: 18px;
  display: grid;
  place-items: center;
  box-shadow: 0 4px 14px rgba(255, 138, 61, 0.28);
}
.brand-name {
  font-size: 14px;
  font-weight: 700;
  letter-spacing: 0.5px;
}
.brand-sub {
  font-size: 9px;
  color: var(--muted);
  letter-spacing: 1.4px;
}
.side-label {
  font-size: 11px;
  color: var(--muted);
  margin-top: 4px;
}
.worlds {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-right: 2px;
}
.world {
  position: relative;
  text-align: left;
  padding: 9px 12px;
  border-radius: 10px;
  background: var(--panel);
  border: 1px solid transparent;
  line-height: 1.45;
  cursor: pointer;
  font: inherit;
  color: inherit;
}
.world:hover {
  border-color: #3a4050;
}
.world.active {
  border-color: var(--accent);
  background: linear-gradient(135deg, rgba(255, 138, 61, 0.16), rgba(255, 138, 61, 0.04));
}
.w-top {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.w-name {
  flex: 0 1 auto;
  min-width: 0;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: text;
}
.w-rename {
  flex: 1 1 auto;
  min-width: 0;
  font: inherit;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 6px;
  color: var(--text);
  background: #0b0d13;
  border: 1px solid var(--accent);
  outline: none;
}
.w-sub {
  font-size: 10px;
  color: #6f7484;
  margin-top: 1px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tag {
  font-size: 9.5px;
  padding: 1px 5px;
  border-radius: 4px;
  background: rgba(255, 138, 61, 0.16);
  color: var(--accent2);
  border: 1px solid rgba(255, 138, 61, 0.28);
  flex: 0 1 auto;
  max-width: 55%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.w-meta {
  font-size: 11px;
  color: var(--muted);
  margin-top: 2px;
}
.w-id {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 6px;
  margin-top: 4px;
}
.id-chip {
  font-family: Consolas, "SF Mono", monospace;
  font-size: 10px;
  letter-spacing: 0.4px;
  color: #b9c0d4;
  background: #10121a;
  border: 1px solid #2a2f3d;
  border-radius: 4px;
  padding: 1px 5px;
}
.id-chip.big {
  display: inline-block;
  cursor: pointer;
  font-size: 11px;
  padding: 2px 6px;
  max-width: 230px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
}
.id-chip.big:hover {
  border-color: var(--accent);
  color: var(--accent2);
}
.w-time {
  font-size: 10px;
  color: #6f7484;
}
.w-remove {
  position: absolute;
  top: 6px;
  right: 8px;
  font-size: 11px;
  color: #5d6272;
  padding: 2px 4px;
  border-radius: 4px;
  opacity: 0;
}
.world:hover .w-remove {
  opacity: 1;
}
.w-remove:hover {
  color: var(--red);
  background: rgba(239, 91, 91, 0.12);
}
.empty {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.8;
  text-align: center;
  padding: 18px 6px;
}
.empty .hint {
  font-size: 10.5px;
  color: #6f7484;
  word-break: break-all;
}
.side-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.side-actions button {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.side-actions button.small {
  padding-left: 8px;
  padding-right: 8px;
}
.dir-err {
  font-size: 10.5px;
  color: #d5a13a;
  line-height: 1.6;
  word-break: break-all;
}

.lang-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 11px;
  color: var(--muted);
}
.lang-select {
  flex: 1;
  min-width: 0;
  padding: 3px 6px;
  font-size: 11px;
  border-radius: 6px;
}

.side-foot {
  font-size: 11px;
  color: var(--muted);
  line-height: 1.7;
  border-top: 1px solid var(--line);
  padding-top: 10px;
}

/* ---------- 主区 ---------- */
.main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg);
}
.top {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 10px;
  padding: 12px 18px;
  border-bottom: 1px solid var(--line);
}
.titles {
  flex: 1 1 260px;
  min-width: 0;
}
.title {
  font-size: 16px;
  font-weight: 700;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
  min-width: 0;
}
.meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 12px;
  font-size: 11px;
  color: var(--muted);
  margin-top: 4px;
}
.meta-item {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  max-width: 100%;
}
.grow {
  flex: 1;
}
.badge {
  font-size: 11px;
  padding: 3px 8px;
  border-radius: 20px;
  background: #2a2e3c;
  color: var(--muted);
}
.badge.warn {
  background: rgba(239, 91, 91, 0.16);
  color: #ff8f8f;
}

.toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 10px;
  padding: 12px 18px;
  border-bottom: 1px solid var(--line);
}
.search {
  flex: 1 1 200px;
  width: 300px;
  max-width: 320px;
  min-width: 140px;
}
.toolbar select {
  max-width: 230px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.check {
  font-size: 12px;
  color: var(--muted);
  display: flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
}
.stat {
  font-size: 12px;
  color: var(--muted);
}

.batch {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 10px 18px;
  background: rgba(255, 138, 61, 0.08);
  border-bottom: 1px solid rgba(255, 138, 61, 0.2);
  font-size: 12px;
}
.bulk-input {
  width: 100px;
}

.table-wrap {
  flex: 1;
  overflow: auto;
  position: relative;
}
table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}
thead th {
  position: sticky;
  top: 0;
  background: #161822;
  z-index: 2;
  font-size: 11px;
  font-weight: 600;
  color: var(--muted);
  text-align: left;
  padding: 9px 12px;
  border-bottom: 1px solid var(--line);
}
tbody td {
  padding: 6px 12px;
  border-bottom: 1px solid #1f222c;
  font-size: 12.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
tbody tr:hover td {
  background: #1a1d27;
}
tbody tr.sel td {
  background: rgba(255, 138, 61, 0.09);
}
tbody tr.dirty td {
  background: rgba(74, 208, 122, 0.08);
}
tbody tr.dirty .num-input {
  border-color: var(--green);
  color: var(--green);
}
.c {
  text-align: center !important;
}
.dim {
  color: var(--muted);
}
.item {
  font-weight: 500;
}
.item .zh {
  color: var(--text);
}
.item .sid {
  margin-left: 8px;
  font-family: Consolas, "SF Mono", monospace;
  font-size: 10.5px;
  color: #6f7484;
}
.w-check {
  width: 42px;
}
.w-player {
  width: 110px;
}
.w-cont {
  width: 130px;
}
.w-num {
  width: 120px;
}
.w-slot {
  width: 64px;
}
.num-input {
  width: 96px;
  padding: 4px 8px;
  text-align: right;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  color: var(--text);
  font-size: 12.5px;
}
.num-input:hover {
  border-color: var(--line);
  background: #141620;
}
.num-input:focus {
  border-color: var(--accent);
  background: #141620;
}
input[type="checkbox"] {
  accent-color: var(--accent);
  width: 14px;
  height: 14px;
  cursor: pointer;
}

.placeholder {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: var(--muted);
  font-size: 13px;
  pointer-events: none;
}
.more {
  padding: 12px 18px;
  font-size: 12px;
  color: var(--muted);
  display: flex;
  align-items: center;
  gap: 8px;
}
.warns {
  padding: 8px 18px;
  font-size: 11px;
  color: #d5a13a;
  border-top: 1px solid var(--line);
  max-height: 60px;
  overflow: auto;
}

.toast {
  position: fixed;
  left: 50%;
  bottom: 28px;
  transform: translate(-50%, 20px);
  background: #232733;
  border: 1px solid #343a4a;
  color: var(--text);
  padding: 10px 18px;
  border-radius: 10px;
  font-size: 12.5px;
  opacity: 0;
  pointer-events: none;
  transition: all 0.2s;
  max-width: 70vw;
  box-shadow: 0 10px 30px rgba(0, 0, 0, 0.4);
}
.toast.show {
  opacity: 1;
  transform: translate(-50%, 0);
}
.toast.ok {
  border-color: rgba(74, 208, 122, 0.5);
}
.toast.err {
  border-color: rgba(239, 91, 91, 0.6);
  color: #ffb3b3;
}
.toast.warn {
  border-color: rgba(213, 161, 58, 0.6);
}
</style>
