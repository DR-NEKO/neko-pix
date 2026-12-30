# NekoPix · Linux 截图与贴图

**0.9.5 预览版**　Rust + GPUI 0.3 + x11rb。目标为 Ubuntu GNOME 原生 X11，包括普通 amd64 主机和 Jetson Orin NX arm64。支持截图、贴图、标注、提字、长截图、录屏剪辑、自由选区、画布美化、多图拼接、动图、公式贴图、实时窗口贴图、悬浮条和组合动作。两个架构均可构建 Debian 安装包。0.9.5 的 arm64 验证使用本地 QEMU。早期版本在 JetPack 7.2.2-b56 的 Orin NX 上实测过隔离 GNOME X11、板载 H.264 编码、双轨录音和剪辑。本版变化见 [0.9.5 贴图显示与右键菜单](docs/0.9.5-贴图显示与右键菜单.md)，录屏平台范围见 [0.4 录屏与剪辑](docs/0.4-录屏与剪辑.md)。

![默认四角锚点和纯图标工具栏](docs/screenshots/v94/corners.png)

## 安装和启动

从 [GitHub Release v0.9.5](https://github.com/DR-NEKO/neko-pix/releases/tag/v0.9.5) 下载与系统架构对应的安装包和 [SHA256 校验清单](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.5/neko-pix-0.9.5.sha256)。可用 `dpkg --print-architecture` 查看架构。请先用 `echo "$XDG_SESSION_TYPE"` 确认当前会话为 `x11`。Ubuntu 登录界面的齿轮菜单里可选择可用的 Xorg 会话。本版不会抓取 Wayland 或 XWayland 桌面。

在下载目录中执行以下命令。若要从源码生成本机安装包，见[开发与测试](#开发与测试)。

```bash
pkg="neko-pix_0.9.5_$(dpkg --print-architecture).deb"
test -f "$pkg" &&
  grep -F "  $pkg" neko-pix-0.9.5.sha256 | sha256sum -c - &&
  sudo apt install "./$pkg" &&
  neko-pix
```

| 安装包 | 本次构建要求 | 运行环境 |
|---|---|---|
| [`neko-pix_0.9.5_amd64.deb`](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.5/neko-pix_0.9.5_amd64.deb) | x86_64，glibc ≥ 2.35 | Ubuntu 22.04 / 24.04 的 Xorg 桌面为首轮目标 |
| [`neko-pix_0.9.5_arm64.deb`](https://github.com/DR-NEKO/neko-pix/releases/download/v0.9.5/neko-pix_0.9.5_arm64.deb) | aarch64，glibc ≥ 2.39 | 按 Ubuntu 24.04 系列构建，Orin NX 上需保留原厂显卡驱动 |

APT 会安装 Tesseract 中英文语言包、中文字体及其他运行依赖，并推荐用于打印预览的 evince。amd64 版依赖 FFmpeg。arm64 请查看下方的媒体工具说明。图形环境需要可用的 Vulkan 或 OpenGL 驱动。可直接在应用列表搜索 NekoPix。关闭面板后仍可用全局快捷键，重新打开应用回到面板。要结束后台进程，使用面板下方「退出」或运行 `neko-pix quit`。结束前先停止录屏并等待导出完成。

## 常用操作

按 **Ctrl+1** 唤起截图，拖出选区并松开鼠标，单按 **2** 贴到桌面。按 **Ctrl+C** 则复制并退出截图。候选框已经对准目标窗口时，可以省去拖选，直接按 **Ctrl+C** 或 **2**。已有剪贴板内容可直接按 **Ctrl+Alt+P** 贴出。

**直接拖边调整大小**。候选窗口还没确认时，鼠标移到任一条边上就能拖动。靠近角落时可同时调宽高。在候选框内部拖动可重新框选，确认后用移动工具拖内部可平移。拖动中按 Esc 撤销本次调整。

在 **偏好设置 → 外观与取色 → 选区锚点** 里可以分别开关四角和边中点，调整形状、尺寸、填充色和描边。默认只显示四角。即使关闭全部锚点，仍可拖动边框。

常用快捷键的用户可用 `neko-pix background` 启动。此时不会打开主面板。对准窗口后立刻复制，可以省去整屏纹理上传和编辑器渲染器初始化。拖动鼠标会立即进入编辑。

| 在哪里 | 怎么操作 |
|---|---|
| 全局 | **Ctrl+1** 截图，升级时保留已保存的自定义按键，**Ctrl+Alt+P** 贴剪贴板，**Ctrl+Alt+R** 恢复最后关闭的一张贴图。面板右上角可修改，也可选 PixPin 预设 Ctrl+1、2、3 |
| 悬浮条 | 主面板 Ctrl+B 显示或隐藏。拖左侧把手移动，右击折叠，拖入文件直接贴图。偏好设置可改三个按钮 |
| 组合动作 | 主面板 Ctrl+W 可设置四组动作和各自的全局快捷键。按顺序勾选保存、复制、贴图等，截图标注后按 Enter 一次完成 |
| 鼠标拖选 | 偏好设置 → 常规，开启 Ctrl+Shift+右键拖选。松开后确认或继续标注 |
| 冻结画面 | 拖动框选或单击窗口，Tab 在窗口、控件、当前屏和桌面间切换。Ctrl+A 选整个桌面，R 复用上次选区，F5 刷新底图。方向键微调，Ctrl+方向键向外扩一像素，Shift+方向键向内缩一像素。拖动整条边可调整大小，Alt 对称缩放，框选中按住空格可以临时平移。按 D 输入坐标与尺寸或保存预设 |
| 自由选区 | 按 S，F 套索、P 多边形、W 多窗口、R 矩形。1 重新选择、2 添加、3 挖空。Enter 确认后可标注，Ctrl+R 还原矩形 |
| 美化 | Shift+B 调圆角、边框、边距、投影与背景，Ctrl+B 记为常用。1 到 4 切换预设，5 调回常用 |
| 取色 | Shift+I 复制指针坐标，「更多 → 选区坐标」复制左上角。按住 Alt 查看像素，Alt+滚轮切换格式。选择模式下 C 复制色值，绘制模式下 C 或 Alt+I 取色到当前工具，Alt+空格生成色卡。桌面快捷键可能拦截 Alt 组合 |
| 标注 | B 矩形、O 椭圆、A 箭头、P 画笔、H 荧光笔、T 文字、N 编号、M 马赛克、X 实色遮挡。更多中有直线、折线、模糊、橡皮擦、聚光灯和局部放大。Shift+W 插入文字或图片水印。图形可调边框、圆角、虚实、独立填充色和透明度。文字支持字体搜索、字号、加粗、自定义描边与底色 |
| 修改 | V 选中对象再移动、改样式或拖动控制点，Ctrl+D 复制，Delete 删除，Ctrl+Z / Ctrl+Y 撤销与重做。输入文字时 Shift+Enter 换行。空格隐藏工具栏 |
| 输出 | Enter、Ctrl+C 或在移动模式双击复制，2 贴图，Ctrl+Shift+T 贴图并复制。Ctrl+S 另存，Ctrl+Shift+S 快速保存。支持 PNG、JPEG、WebP、BMP、TIFF、AVIF、PDF。可指定尺寸、目录、模板及适用的质量和透明度 |
| 粘回 | 截图按 Ctrl+Shift+V，核对顶部的目标应用，按 Enter 复制并请求粘回。只对本次截图生效，无法验证时只复制 |
| 窗口贴图 | 选区中心对准窗口内容，按 Alt+W。1 / 2 右转或左转，3 / 4 左右或上下翻转，0 复位，P 固定为图片 |
| 贴图 | 右键松开显示菜单，Esc 关闭菜单并返回贴图。支持剪贴板图片、文字、基本富文本、色值和文件列表。拖入图片或文件可直接贴。滚轮缩放，Ctrl+滚轮调整透明度，Alt+滚轮细调，中键复位。T 置顶，L 锁定，Alt+P 穿透。点左上角恢复点击，或在面板解除全部穿透 |
| 自动提字 | 普通静态贴图默认在本机识别，直接拖选文字后 Ctrl+C。按住 Shift 可从文字上直接拖动贴图，放大后则平移画面。点空白取消选字，再按 Ctrl+C 复制图片。私密和动态贴图跳过自动识别。见[贴图选字](docs/0.9-贴图选字.md) |
| 续编 | 空格调出标注栏，K 裁剪，Enter 应用。右键或 F10 查看变换、显示和隐私操作。Ctrl+Shift+C 复制卡片原文或路径。Esc 或双击关闭，Shift+C 提字 |
| 拼图 | 截图、贴图或管理器多选后按 Ctrl+J 加入，按 A 继续截图。1 竖排、2 横排、3 自由。Ctrl+D 存草稿，Ctrl+O 重开。文件、拖放或粘贴均可添加图片 |
| 动图 | 打开 GIF、APNG、动态 WebP。K / Enter 播放或暂停，← → 逐帧，↑ ↓ 调速，Home 回到首帧。复制和保存针对当前帧 |
| 公式 | 主面板按 Ctrl+F，输入 LaTeX。Ctrl+Enter 贴到桌面，Ctrl+Alt+C 复制透明图，Ctrl+Shift+C 复制源码 |
| 贴图管理 | 面板可查看贴图、截图、选区和已关闭项目。管理器中多选可批量移动、对齐、保存或分组。设置中可选开机启动、保存历史和重启恢复 |
| 提字 | Shift+C 左右对照、拖选、校正、复制或存 TXT。Ctrl+L 切换语言与版式，Ctrl+J 合并换行，Ctrl+E 处理空格，Ctrl+P 转标点。Ctrl+Shift+X 快速提字。贴图按 Y 直接选字，Ctrl+U 划线，Ctrl+H 高亮 |
| 桌面 | 文件管理器选中图片后用 NekoPix 打开，也可在「常规」中启用右键脚本。选区和贴图按 Ctrl+P 打开系统打印预览 |
| 扫码 | Ctrl+K 读取二维码或条码。剪贴板文字可通过托盘或命令生成二维码 |
| 脱敏 | Ctrl+Shift+M 检查敏感字段，单击切换、拖选补框、空格预览原文。确认后应用实色遮挡。识别可能遗漏，分享前务必核对 |
| 长图 | 框选可滚动内容，按 L 向下拼接，或 Shift+L 向右拼接。可手动或点自动滚动图标再将指针移回目标窗口。失焦、遮挡、指针移出时自动暂停。支持回退重接、裁首尾、删中段和分段保存。完成后可继续标注 |
| 录屏 | 选区按 **G** 静音快录，**Shift+G** 或点「录屏」选声音、摄像头、倒计时和帧率。主面板「录屏」可录整个桌面。F8 暂停或继续，F9 停止。支持已选窗口当前所在的固定区域 |
| 键鼠提示 | 录屏工作台按需开启点击波纹和修饰键提示，录制时叠入成片，未记录正文按键 |
| 回放 | 空格播放或暂停。拖选后 Delete 删除，K 仅留选段，Ctrl+Z 撤销。可分别调系统音和麦克风，Ctrl+S 导出 MP4、GIF 或动态 WebP，Ctrl+C 复制文件 |

长图和录屏读取实时桌面，需使用未标注选区。长图请在选区外留出工具条空间，成品上限为 192 MiB 或滚动方向 60,000 px。录屏没有位置放控制条时会先倒计时再隐藏，用 F8 可暂停并找回控制条。音频和摄像头默认关闭。奇数宽高只在输出边缘补黑。帧率为目标值，编码过载可能掉帧。

Jetson 系统优先提供的 FFmpeg 构建可能缺少 X11 采集或软件编码。先运行 `neko-pix media check`。只有检查失败才需要准备兼容工具。可从录屏工作台主动下载，或运行 `neko-pix media install`，通过本机 Ubuntu 软件索引下载并解包到当前用户目录，保留系统驱动。希望终端也能用时，可参考[当前用户的 FFmpeg 安装方式](docs/0.4-录屏与剪辑.md#让终端和应用都能使用-ffmpeg)。arm64 软件包只建议安装 ffmpeg，避免主动引入不兼容的默认版本。

### 文件和隐私

- 默认输出到系统图片目录下的 `NekoPix/`，通常为 `~/Pictures/NekoPix/`。保存失败时保留表单。遇到同名文件自动加序号。面板左下可打开目录。
- 「偏好设置 → 分动作保存」给截图、贴图、录屏、识别文本等指定不同目录和名称。复制、贴图、提字时额外存图需要主动开启。可选清理仅对新生成的未改动自动副本生效，使用桌面回收站。
- 拼图草稿需要手动保存，包含所有参与拼图的独立素材。互相遮住的部分也可以重排后看到。请先对原图做实色遮挡，分享成品时只发导出图。含私密素材时禁用存草稿。
- 录屏草稿和图片历史分别管理。快录成功后清除原片。回放剪辑默认保留原始分轨，可到「录屏 → 待处理」继续或删除。私密录屏只在手动导出后生成成片，退出前请确认是否需要保存。
- 默认仅在内存保留近期操作，每类上限 24 条、7 天，还受内存预算限制。设置中可禁用历史、单独开启跨重启历史或恢复贴图。持久化使用合成后的像素，重启后无法再拆开原来的标注。正常退出前保留可编辑图层的贴图仍能撤销遮挡。
- 截图时按 Q 进入私密模式，跳过本应用的历史与自动保存。敏感信息用 **X 实色遮挡**，检查最终图片再分享。手动保存、录屏成片、外部剪贴板管理器中的副本需自行管理。退出后 X11 可能释放剪贴板。
- 按 XDG 目录配置写入。默认配置位于 `~/.config/neko-pix/`，全局按键使用 `settings.json`，其他设置使用 `options.json`。历史和布局位于 `~/.local/share/neko-pix/`。自动启动需用户主动启用。

### 命令行

同一用户和 X11 DISPLAY 使用同一后台进程。可在 GNOME 自定义快捷键中调用命令。托盘需要桌面提供 StatusNotifier 支持。退出时用面板「退出」或 `neko-pix quit`，录屏应先停止并等导出完成。

```bash
neko-pix capture --delay 3 --cursor --private
neko-pix cancel
neko-pix capture --rect 100,100,640,400
neko-pix capture --screen
neko-pix capture --last
neko-pix pin /path/to/image.png
neko-pix files /path/to/a /path/to/b
neko-pix qr
neko-pix read /path/to/document.png --json
neko-pix models
neko-pix open "图 A.png" "图 B.png"
neko-pix desktop status
neko-pix scan /path/to/code.png
neko-pix record --rect 100,100,640,400 --edit --fps 24 --delay 3
neko-pix record --rect 100,100,640,400 --clicks --modifiers
neko-pix pause
neko-pix resume
neko-pix stop
neko-pix recover
neko-pix collage a.png b.png
neko-pix formula '\frac{a+b}{2}' --out formula.png
neko-pix bar show
neko-pix run --profile 1
neko-pix run --do copy,save,pin --last
neko-pix run --do save,collage --file a.png --file b.png
neko-pix pins
neko-pix history
neko-pix settings
neko-pix --help
```

## 开发与测试

项目固定 Rust 1.101.0 和 Cargo.lock。Ubuntu 可用以下命令准备原生构建，需已有 rustup。板端原生构建与主机交叉构建见 [ARM64 构建说明](docs/ARM64构建.md)。

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev \
  libfontconfig-dev libfreetype-dev libxcb1-dev libx11-dev libssl-dev
rustup toolchain install 1.101.0 --profile minimal --component rustfmt
cargo test --locked
CARGO_PROFILE_RELEASE_OPT_LEVEL=1 cargo build --release --locked
scripts/package-deb.sh target/release/neko-pix dist
```

[0.9.5 贴图显示与右键菜单](docs/0.9.5-贴图显示与右键菜单.md) · [0.9.4 选区锚点与快速复制](docs/0.9.4-选区锚点与快速复制.md) · [0.9.3 快速复制与资源回收](docs/0.9.3-快速复制与资源回收.md) · [0.9.2 截图响应与后台内存](docs/0.9.2-截图响应与后台内存.md) · [0.9.1 快捷贴图与性能](docs/0.9.1-快捷贴图与性能.md) · [0.9 桌面兼容与性能](docs/0.9-桌面兼容与性能.md) · [0.8 窗口贴图与键鼠操作](docs/0.8-窗口贴图与键鼠操作.md) · [0.7 悬浮条与组合动作](docs/0.7-悬浮条与组合动作.md) · [0.6 拼图与公式贴图](docs/0.6-拼图与公式贴图.md) · [0.5 自由选区与美化](docs/0.5-自由选区与美化.md) · [0.4 录屏与剪辑](docs/0.4-录屏与剪辑.md) · [0.3 识别、长图与验证](docs/0.3-识别与长图.md) · [0.2 验证记录](docs/0.2-截图与贴图.md) · [前版验证及环境说明](docs/预览版验证.md) · [界面调研](docs/界面调研与交互.md) · [功能对照与验收](docs/功能对照与验收.md) · [平台与交付](docs/平台与交付计划.md)

## 与正式版目标的距离

按当前范围分别跟踪 40 组核心和 16 组扩展，详见[验收表](docs/功能对照与验收.md)。0.9 仍是预览版，实机多屏和板载 GPU 高负载下的交互延时尚未完成验收。
