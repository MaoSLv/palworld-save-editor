<p align="center">
  <img src="src-tauri/icons/icon.png" width="140" alt="Palworld Save Editor logo">
</p>

<h1 align="center">Palworld Save Editor</h1>

<p align="center">Tauri 2 + Vue 3 + Rust · a portable item editor for Palworld local saves</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6?logo=windows&logoColor=white" alt="platform">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="license">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" alt="tauri">
  <img src="https://img.shields.io/badge/i18n-16%20languages-FF8A3D" alt="languages">
</p>

<p align="center">English | <a href="README.md">简体中文</a></p>
<p align="center">
  <img width="1142" height="792" alt="image" src="https://github.com/user-attachments/assets/26a1030b-38d7-4e65-8015-b8e4b83444df" />
</p>


> 🌐 UI and item names are available in 16 languages — follows your system language by default, switchable at the bottom-left.
>
> ⚠️ For **local single-player / host saves only**. Do not use on official servers or other people's saves.

## 📦 Download

Get `PalworldSaveEditor-win-x64.zip` from [Releases](../../releases/latest), unzip it and run `PalworldSaveEditor.exe`.
Keep `ooz.exe` in the same folder as the exe.

- Requirements: Windows 10 / 11 x64 (WebView2 is built into Win11; Win10 users may be prompted to install it)
- 16 languages: Simplified Chinese, Traditional Chinese, English, 한국어, Русский, Español, Español (MX), Português (BR), Français, Deutsch, Italiano, Polski, Türkçe, Bahasa Indonesia, ไทย, Tiếng Việt

## ✨ Features

- 🗺️ Auto-detects all worlds under `%LOCALAPPDATA%\Pal\Saved\SaveGames`, sorted by last played
- 📁 **Add any save folder**: moved accounts, other drives, dedicated-server saves — added paths are remembered
- 🆔 Each world card shows a **unique save ID** (the world folder GUID), last-modified time, file size and player count; ID is copyable in one click
- ✏️ **Custom display names**: every new world is called `Palpagos Islands` and cannot be renamed in-game —
  double-click a card to give it a local alias (stored in localStorage only, the save file is untouched)
- 🎒 Lists every item a player owns: inventory, weapon slots, armor slots, food slots, key items and Pal storage
- 🏷️ **Official item names in 16 languages**: Simplified/Traditional Chinese, English, 한국어, Русский and more (2009 entries), following the UI language
- 🌐 **16 UI languages**: follows your system language by default, switchable at the bottom-left; unknown names fall back to the raw item ID
- 👥 **Other players in co-op worlds are listed by their real nickname** (read from `CharacterSaveParameterMap → NickName`),
  host is selected by default so you cannot edit a friend's inventory by accident
- 🔍 Filter by player, search by item name or ID (`PalSphere`, `AssaultRifleBullet`, `DogCoin`, …)
- ⚡ Single or batch quantity edits; one-click "set to 9999" (the usual stack cap)
- 💾 Every save is backed up first to `backups\Level_yyyyMMdd_HHMMSS.sav`
- 🛡️ Detects whether the game is running: just return to the title screen to edit — no need to fully quit

## 🚀 Quick start

1. Save in-game and **return to the title screen** — you do **not** need to fully exit the game.
   Do not edit while still inside a world, or the in-memory state will overwrite the file
2. Open the exe, pick a world on the left, click **Reload** at the top-right to read the latest save,
   then edit quantities in the table (click a quantity cell and press Enter; select multiple rows to batch edit or set 9999)
3. Click **Save changes** — the original is backed up, then the file is written back
4. Go back to the game and enter the world again

Rollback: copy the latest `Level_*.sav` from `backups\` over `Level.sav` in the save folder.

> 💡 Keep counts within the stack limit (usually **9999** for stackable items). Above the limit the item may still show up and partly work, but it can no longer be stored in chests, dropped, or moved — e.g. DogCoin set to 99999999 behaves this way.

## 🛠️ Compatibility & maintenance

- Tested on Windows 11 x64, Steam version of Palworld (save format as of Dec 2026, GVAS v3)
- Quantity edits only — **no adding new items**; the newer `CNK` chunked save format is not supported
- Saves store quantities only, not stack limits; limits are defined by the game's item data and the app does not currently display per-item limits
- Game updates may change the save format; compatibility is **not guaranteed**, maintenance is best-effort
- Item names are extracted from the game's own localization table (`DT_ItemNameText_Common`); no game assets are bundled

## ⚠️ Disclaimer

This tool is for personal adjustments to **your own single-player saves** and is not affiliated with Pocketpair.
Modifying saves may affect achievements or multiplayer fairness, or be flagged by servers; you bear full responsibility.
The author is not liable for any corrupted saves or data loss — always keep your own backup.
`ooz.exe` is a third-party Oodle decoder used only for save-format interoperability.

## 📄 License

MIT
