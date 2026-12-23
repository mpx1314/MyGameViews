# 本机已配置的游戏（7 款）

配置日期：2026-12-23。数据根目录：`%LOCALAPPDATA%\MyGameViews`。

- `config\library.json`：7 款游戏，`selected_id = g0000000000030003`（漫威蜘蛛侠 2），`minimize_on_play = true`。
- `media\`：每款游戏的封面（600×900，2:3）与横幅（1920×1080，16:9），均为本程序使用的本地图片文件；另保留了从 exe 提取的 256px 图标作为素材来源。
- `records\records.json`：初始为空（`{"version":1,"games":{}}`），首次实际游玩后开始记录。

| # | 游戏 | 游戏程序（工作目录同目录） | 启动器 / 作弊器（`launcher`） |
| --- | --- | --- | --- |
| 1 | 欧陆风云 V | `G:\GameFiles\zipgame\Europa Universalis V\Europa Universalis V\binaries\eu5.exe` | `C:\Users\mj\Desktop\ZBQ\Europa Universalis V v1.0-v1.3.1 Plus 33 Trainer.exe` |
| 2 | 群星 | `G:\GameFiles\zipgame\Stellaris\Stellaris\stellaris.exe` | — |
| 3 | 漫威蜘蛛侠 2 | `G:\GameFiles\zipgame\Marvel's Spider-Man 2\Marvel's Spider-Man 2\Spider-Man2.exe` | `C:\Users\mj\Desktop\ZBQ\Marvels Spider-Man 2 v1.130 Plus 22 Trainer.exe` |
| 4 | 哈迪斯 II | `G:\GameFiles\zipgame\Hades.II.Build.25481925\Hades.II.Build.25481925\Ship\Hades2.exe` | `C:\Users\mj\Desktop\ZBQ\Hades II Early Access Plus 14 Trainer Updated 2024.10.19.exe` |
| 5 | 空洞骑士：丝之歌 | `G:\GameFiles\zipgame\Hollow Knight Silksong\Hollow Knight Silksong\Hollow Knight Silksong\Hollow Knight Silksong.exe` | — |
| 6 | 超英派遣 | `G:\GameFiles\zipgame\超英派遣\Dispatch\Dispatch\Binaries\Win64\Dispatch-Win64-Shipping.exe` | — |
| 7 | 诸天刷宝录 | `G:\GameFiles\zipgame\放置游戏\诸天刷宝录\game.exe` | — |

## 配置说明

- 所有游戏参数均为空数组；启动器参数为空数组；`launcher_workdir` 为作弊器所在目录 `C:\Users\mj\Desktop\ZBQ`。
- 作弊器映射为「启动器」（`启动器` 按钮只打开它、不计时；`同时启动` 为「先启动游戏再启动作弊器」；`launcher_runs_game = false`）。`match_rule` 填写了游戏 exe 的完整路径，直接启动时按该进程的 pid + 创建时间追踪，作弊器进程不计时。
- 有作弊器、有对应游戏的 3 款：欧陆风云 V、漫威蜘蛛侠 2、哈迪斯 II。其余 4 款首页「启动器」按钮置灰。
- 哈迪斯 II 使用 `Ship\Hades2.exe`（`Ship\steam_settings` 是完整的 Goldberg 配置目录；`Release\Hades2.exe` 旁的 `steam_settings` 只有 1 字节，会导致无法正常读取配置）。
- 超英派遣使用 `Dispatch\Binaries\Win64\Dispatch-Win64-Shipping.exe`（UE 真实游戏进程）；根目录 288 KB 的 `Dispatch.exe` 只是引导程序，已忽略。`.rne`、`steam_emu.ini` 为打包残留。
- 空洞骑士：丝之歌忽略 `UnityCrashHandler64.exe`。
- 诸天刷宝录为 NW.js 游戏，游戏进程为 `game.exe`；同目录的 `ZTIAN.exe`（约 498 MB）是自解压安装包，不是游戏程序，未加入游戏库。
- `G:\GameFiles\zipgame\明末` 只有未下载完成的 `.rar.qkdownloading` 分卷，没有可执行游戏，未加入；`C:\Users\mj\Desktop\ZBQ` 中其余 18 个作弊器没有对应游戏，按「有作弊器没游戏就不管」忽略：

  007 First Light、Assassin's Creed Odyssey、Black Myth Wukong、Borderlands 3、Dynasty Warriors 8、Hades（1 代）、Hearts of Iron IV、Hollow Knight（1 代）、Humankind、Octopath Traveler II（2 个版本）、Palworld、Pathfinder Wrath of the Righteous、PC Building Simulator、Red Dead Redemption 2、Sekiro、Civilization VI、Witcher 3。

- 封面/横幅为本项目生成的本地图（非联网下载，无第三方素材文件）；如需换成自己的图片，在「配置」页点击「选择封面 / 选择横幅」即可，程序会即时生成缓存缩略图。
