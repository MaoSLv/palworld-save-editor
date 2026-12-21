<p align="center">
  <img src="src-tauri/icons/icon.png" width="140" alt="Palworld Save Editor logo">
</p>

<h1 align="center">帕鲁存档修改器 · Palworld Save Editor</h1>

<p align="center">Tauri 2 + Vue 3 + Rust · 免安装的《幻兽帕鲁》本地存档物品修改器</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?logo=windows&logoColor=white" alt="platform">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="license">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" alt="tauri">
  <img src="https://img.shields.io/badge/i18n-16%20languages-FF8A3D" alt="languages">
</p>

<p align="center"><a href="README.en.md">English</a> | 简体中文</p>
<p align="center">
  <img width="1142" height="792" alt="image" src="https://github.com/user-attachments/assets/eafb8e4e-eced-4273-bd1c-bee99ad335b6" />
</p>


> 🌐 界面与物品名支持 16 种语言，默认跟随系统语言，左下角随时切换。
>
> ⚠️ 仅适用于**本地单人 / 主机存档**。联机、官方服务器、他人存档请勿使用。

## 📦 下载

到 [Releases](../../releases/latest) 下载 `PalworldSaveEditor-win-x64.zip`，解压后双击 `PalworldSaveEditor.exe`。
`ooz.exe` 必须和 exe 放在同一目录，不要单独挪走。

- 系统要求：Windows 10 / 11 x64（Win11 自带 WebView2；Win10 如缺失会提示安装）
- 支持 16 种语言：简体中文、繁體中文、English、한국어、Русский、Español、Español (MX)、Português (BR)、Français、Deutsch、Italiano、Polski、Türkçe、Bahasa Indonesia、ไทย、Tiếng Việt

## ✨ 功能

- 🗺️ 自动扫描 `%LOCALAPPDATA%\Pal\Saved\SaveGames` 下所有世界，按最近游玩排序
- 📁 **可添加任意存档目录**：换账号、搬盘、专用服务器存档都能加载，添加过的路径会记住
- 🆔 每张卡片显示**存档唯一 ID**（世界文件夹 GUID）、最近保存时间、文件大小、人数，ID 可一键复制
- ✏️ **可给存档起备注名**：游戏新建世界都叫 `Palpagos Islands` 且游戏内无法改名，
  双击卡片名字即可在本机改名（只存 localStorage，不动存档），卡片仍保留"原名"
- 🎒 列出玩家身上所有物品：背包、武器栏、护甲栏、食物栏、关键物品、帕鲁终端仓库
- 🏷️ **16 种语言的官方物品名**：简体中文、繁體中文、English、한국어、Русский 等（2009 条），跟随界面语言自动切换
- 🌐 **界面 16 种语言**：默认跟随系统语言，左下角可随时切换；表里没有的名称才显示原始 ID
- 👥 **联机世界的其他角色单独列出真实昵称**（读 `CharacterSaveParameterMap` 的 `NickName`，
  中英文都支持），默认只看主机玩家，下拉可切到好友角色，避免误改别人背包
- 🔍 按玩家筛选、按中文名或英文 ID 搜索（`汪汪`、`帕鲁球`、`dog`、`PalSphere` 等）
- ⚡ 单选 / 多选批量改数量，一键设为 9999（常见物品的堆叠上限）
- 💾 保存前自动备份原档到 `backups\Level_yyyyMMdd_HHMMSS.sav`
- 🛡️ 检测游戏是否在运行并提示：退回主标题界面即可保存，不必完全退出游戏

## 🚀 快速上手

1. 在游戏内存档并**退回主标题界面**即可，不需要完全退出游戏（完全退出当然也可以）。
   不要停留在世界里面改，否则游戏内存里的旧数据会覆盖文件
2. 打开 exe，左侧选世界，点右上角「重新加载」读取最新存档，在右侧表格改数量（点数量格输入，回车生效；勾多行可批量改 / 设为 9999）
3. 点右上角「保存改动」，自动备份原档后再写回
4. 回到游戏重新进入世界即可看到

出问题：把 `backups\` 里最近一个 `Level_*.sav` 覆盖回存档目录的 `Level.sav` 即可回滚。

> 💡 建议不超过堆叠上限（大多数可堆叠物品为 **9999**）。超过上限后游戏内可能仍能看到、也能部分使用，但会无法存入箱子、无法丢弃或无法转移，例如把汪汪币改成 99999999 就会出现这种情况。

## 🛠️ 兼容性 & 维护

- 验证环境：Windows 11 x64，Steam 版《幻兽帕鲁》（2026-12 的存档格式，GVAS v3）
- 只改数量，**不新增物品**；不支持新版 `CNK` 分块存档
- 存档本身只记录数量，不记录物品上限；上限由游戏内物品数据决定，本工具暂不显示每件物品的实际上限
- 游戏更新可能改变存档格式，本项目**不保证后续兼容，随缘维护**
- 物品名称提取自游戏自带的本地化文本表（`DT_ItemNameText_Common`），不含任何游戏资源文件

## ⚠️ 免责声明

本工具仅用于玩家对自己**单机存档**的个性化调整，与 Pocketpair 无关。
修改存档可能影响成就、联机公平性，或被服务器判定异常，后果由使用者自行承担；
作者不对任何存档损坏、数据丢失负责，使用前请务必自行备份。
`ooz.exe` 为第三方 Oodle 解压组件，仅作存档格式互操作使用。

## 📄 License

MIT
