# GPUI Linux 的 NekoPix 补丁

此目录取自 crates.io 的 `gpui_platform_linux` 0.3.0，包内标记的源码版本为 `531fd5df2f7fb9c6f8406f885c5254dfa5755ba9`，原始压缩包 SHA-256 为 `661f1ddbc3dd778f083f4bdffc931dfc13ad02c6d4c1b6b434c4b85dbcf12f51`。上游为 [GPUI](https://github.com/zed-industries/gpui)，版权归 Zed Industries, Inc.。本地修改沿用 Apache-2.0，随源码保留 [LICENSE-APACHE](LICENSE-APACHE)，修改过的 Rust 文件在首行标明变更。

## 改动原因

NekoPix 使用字母键选择标注工具。GPUI 0.3.0 在画布获得焦点时也会把按键发给 XIM，中文模式下按 A 容易弹出拼音候选窗。连接输入法与首个窗口获得焦点的先后顺序也会变化。原有代码可能在窗口 ID 或输入法 ID 仍为零时就创建输入上下文，导致 Fcitx5 拒绝请求，在应用重启前无法继续使用中文输入。

输入法部分涉及 `src/linux/x11/` 中的三个文件。

- `client.rs` 只转发当前焦点窗口内已注册文字输入处理器的按键。窗口失焦或关闭时释放上下文。首键之前也发送插入点，兼容将预编辑放在独立候选窗的前端。有预编辑时按 Esc 直接重置相应的 XIM 输入上下文并清除标记。这样即便 IBus 1.5.29 的 X11 同步模式漏发隐藏通知，选区也能恢复，底层窗口仍保持打开。
- `xim_handler.rs` 等待协议握手和窗口焦点都就绪后创建一个上下文，忽略旧上下文的延迟回复，处理拼音增量更新和插入点。相同位置只发送一次，失焦或重置时清空缓存。
- `window.rs` 提供输入处理器状态，向 GPUI 传递以 UTF-16 表示的预编辑光标位置。

## X11 键盘自动重复

`src/linux/x11/client.rs` 将相同键码和时间戳的连续松开与按下事件识别为自动重复，并标记 `is_held`。保留不同按键各自的松开事件。应用可据此区分按住旋转键与快速点按两次，同时保留方向键和文字输入的连续重复。升级时请用 `pin-repeat`、`gnome-pin-repeat` 和 `keys-local` 验证后再移除相应补丁。

## 验证与移除

在开启 XIM 的 Xvfb 隔离桌面运行下列命令。依赖、截图和覆盖范围见项目的 [中文输入法验证](../../docs/0.9-中文输入法.md)。

```sh
cargo test --locked input::tests
cargo build --locked
for suite in ime-ibus ime-fcitx ime-fcitx-default gnome-ime-ibus gnome-ime-fcitx editor; do
    tests/smoke-x11.sh target/debug/neko-pix "$suite" || exit 1
done
```

`ime-fcitx` 在测试配置中启用 `UseOnTheSpot=True`，`ime-fcitx-default` 保留 XIM 前端默认值。两项均检查首段拼音的候选窗位置。复验 IBus 同步模式时，先确认没有继承 `IBUS_ENABLE_SYNC_MODE=0`，并检查 Esc 后的选区复制结果。

升级 GPUI 时先用上游版本单独运行这些场景。确认 IBus 和 Fcitx5 在冷启动、失焦后重新输入、跨窗口切换以及退出输入后使用工具快捷键均正常，即可移除输入法部分。两个补丁都可移除时再删除 Cargo.toml 中的本地替换，更新 Cargo.lock 并移除此目录。验证 amd64 与 arm64 两种构建，同时保留未启用 XIM 的基础回归。

## X11 截图首帧

`src/initial_popup.rs` 与 `src/gpui_platform_linux.rs` 提供只生效一次的应用标识匹配回调。`src/linux/x11/window.rs` 在图形渲染器创建前交出同一个原生窗口的连接、ID、像素深度和缩放比例。上层 [first_frame.rs](../../src/xdesktop/first_frame.rs) 只对新截取的完整桌面绘制冻结帧、蒙层和候选窗边界。贴图重编、已有标注或遮挡、自由裁剪等情形均跳过此回调。注册只持弱引用，窗口创建失败后不保留图像。缺少 RENDER 或格式不兼容时继续 GPUI 正常绘制。可用 `NEKOPIX_NO_PREVIEW=1` 单独禁用此项。

升级上游后检查是否已有等效功能，运行 `tests/smoke-x11.sh target/release/neko-pix latency` 及 `gnome-latency`，比较两种 CPU 架构的首次和重复唤起延时，并检查轮廓出现后立即复制的图像、关闭和快捷键。上游满足这些要求时一并移除回调、应用端 first_frame 模块和注册代码。

